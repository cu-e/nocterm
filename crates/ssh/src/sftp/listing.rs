//! Directory listing within entry and byte budgets.
use super::*;
use futures::stream::{self, FuturesUnordered};
use std::iter::repeat_with;

const INITIAL_PAGE_WINDOW: usize = 2;
const PAGE_WINDOW: usize = 8;
const LINK_WINDOW: usize = 8;

#[derive(Default)]
pub(super) struct ListingBudget {
    pub(super) entries: usize,
    pub(super) bytes: usize,
    pub(super) pages: usize,
}
impl ListingBudget {
    pub(super) fn page(&mut self) -> Result<(), FsError> {
        self.pages += 1;
        if self.pages > MAX_DIRECTORY_ENTRIES {
            return Err(FsError::Other(
                "remote directory listing exceeds the supported page limit".into(),
            ));
        }
        Ok(())
    }
    pub(super) fn entry(&mut self, name: &str) -> Result<(), FsError> {
        if name.is_empty() || name.contains(['/', '\0']) {
            return Err(FsError::Other(
                "remote directory contains an invalid entry name".into(),
            ));
        }
        self.entries += 1;
        self.bytes = self.bytes.saturating_add(name.len());
        if name.len() > MAX_ENTRY_NAME
            || self.entries > MAX_DIRECTORY_ENTRIES
            || self.bytes > MAX_DIRECTORY_BYTES
        {
            return Err(FsError::Other(
                "remote directory listing exceeds the supported size limit".into(),
            ));
        }
        Ok(())
    }
}
pub(super) async fn read_dir(
    sftp: &Sftp,
    dir: &str,
    purpose: ListingPurpose,
    reply: &mut Answer<Vec<DirEntry>>,
) -> Result<Vec<DirEntry>, FsError> {
    let handle = sftp
        .raw
        .opendir(dir)
        .await
        .map_err(|e| fs_error(e, dir))?
        .handle;
    let result = {
        let listing = async {
            let mut entries = collect_directory(sftp, dir, &handle).await?;
            if matches!(purpose, ListingPurpose::Browse) {
                enrich_links(sftp, dir, &mut entries).await;
            }
            Ok(entries)
        };
        tokio::pin!(listing);
        tokio::select! {
            biased;
            () = reply.cancellation() => Err(FsError::NotConnected),
            result = &mut listing => result,
        }
    };
    // Even a cancelled listing closes its opened directory before releasing the worker.
    sftp.raw.close(handle).await.map_err(|e| fs_error(e, dir))?;
    result
}

async fn collect_directory(
    sftp: &Sftp,
    dir: &str,
    handle: &SftpHandle,
) -> Result<Vec<DirEntry>, FsError> {
    let requests = || repeat_with(|| sftp.raw.readdir(handle));
    // One page and EOF can share a round trip on a small directory. Only
    // widen the window after both initial replies contained pages. Keep
    // replies in request order even when the peer sends them out of order.
    let initial = stream::iter(requests().take(INITIAL_PAGE_WINDOW)).buffered(INITIAL_PAGE_WINDOW);
    let mut pages = initial.chain(stream::iter(requests()).buffered(PAGE_WINDOW));
    let mut entries = Vec::new();
    let mut budget = ListingBudget::default();
    while let Some(page) = pages.next().await {
        match page {
            Ok(names) => {
                budget.page()?;
                for name in names.files {
                    budget.entry(&name.filename)?;
                    if name.filename != "." && name.filename != ".." {
                        entries.push(entry(name.filename, &name.attrs));
                    }
                }
            }
            Err(SftpError::Status(status)) if status.status_code == StatusCode::Eof => break,
            Err(e) => return Err(fs_error(e, dir)),
        }
    }
    Ok(entries)
}

async fn enrich_links(sftp: &Sftp, dir: &str, entries: &mut [DirEntry]) {
    let mut pending = FuturesUnordered::new();
    for entry in entries.iter_mut().filter(|entry| entry.is_symlink) {
        pending.push(enrich_link(sftp, dir, entry));
        if pending.len() == LINK_WINDOW {
            pending.next().await;
        }
    }
    while pending.next().await.is_some() {}
}

async fn enrich_link(sftp: &Sftp, dir: &str, entry: &mut DirEntry) {
    if let Ok(target) = sftp.raw.stat(path::join(dir, &entry.name)).await {
        entry.kind = entry_kind(target.attrs.file_type());
        entry.size = target.attrs.size;
    }
}
