//! Test-only directory capabilities backed by session's shared in-memory ports.
//! No native traversal or private filesystem tree is implemented here.
use crate::directory::{
    CompletionKind, Directory, DirectoryError, DirectoryFuture, DirectoryListing, DirectoryRead,
    DirectoryReaders,
};
use nocterm_session::{
    RemoteFs,
    local_fs::{CancelFlag, ListingLimits, LocalFs},
};
use std::sync::Arc;

pub struct MemoryDirectoryReaders {
    local: Arc<dyn LocalFs>,
}
impl MemoryDirectoryReaders {
    pub fn new(local: Arc<dyn LocalFs>) -> Self {
        Self { local }
    }
}
impl DirectoryReaders for MemoryDirectoryReaders {
    fn local(&self) -> Arc<dyn DirectoryRead> {
        Arc::new(MemoryDirectoryReader::local(self.local.clone()))
    }
    fn remote(&self, source: Arc<dyn RemoteFs>) -> Arc<dyn DirectoryRead> {
        Arc::new(MemoryDirectoryReader::remote(source))
    }
}
/// Adapts existing session test capabilities; arbitrary native implementations must
/// never be supplied to this test-only owner.
pub struct MemoryDirectoryReader {
    source: MemorySource,
}
enum MemorySource {
    Local(Arc<dyn LocalFs>),
    Remote(Arc<dyn RemoteFs>),
}
impl MemoryDirectoryReader {
    pub fn local(source: Arc<dyn LocalFs>) -> Self {
        Self {
            source: MemorySource::Local(source),
        }
    }
    pub fn remote(source: Arc<dyn RemoteFs>) -> Self {
        Self {
            source: MemorySource::Remote(source),
        }
    }
}
impl DirectoryRead for MemoryDirectoryReader {
    fn absolute(&self, path: &str) -> Option<Directory> {
        match self.source {
            MemorySource::Local(_) => Directory::local_absolute(path),
            MemorySource::Remote(_) => Directory::remote_absolute(path),
        }
    }
    fn home(&self) -> DirectoryFuture<Directory> {
        match &self.source {
            MemorySource::Local(source) => {
                let source = source.clone();
                Box::pin(async move {
                    source
                        .home()?
                        .map(Directory::Local)
                        .ok_or(DirectoryError::HomeUnavailable)
                })
            }
            MemorySource::Remote(source) => {
                let future = source.home();
                Box::pin(async move { Ok(Directory::Remote(future.await?)) })
            }
        }
    }
    fn completions(
        &self,
        directory: Directory,
        cancel: CancelFlag,
        kind: CompletionKind,
    ) -> DirectoryFuture<DirectoryListing> {
        match (&self.source, directory) {
            (MemorySource::Local(source), Directory::Local(path)) => {
                let source = source.clone();
                Box::pin(async move {
                    Ok(DirectoryListing::local_completions(source.browse_entries(
                        &path,
                        ListingLimits::default(),
                        &cancel,
                        kind.into(),
                    )?))
                })
            }
            (MemorySource::Remote(source), Directory::Remote(path)) => {
                let future = source.read_dir(&path);
                Box::pin(async move {
                    cancel.check()?;
                    let entries = future.await?;
                    cancel.check()?;
                    DirectoryListing::remote(path, entries, kind)
                })
            }
            _ => Box::pin(async { Err(DirectoryError::SourceMismatch) }),
        }
    }
}
