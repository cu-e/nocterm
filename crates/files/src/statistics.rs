//! Folder statistics for both Explorer halves: what may be counted, the
//! running count and the background walks.

use crate::IndexingSettings;
use futures::{StreamExt as _, channel::mpsc};
use gpui_kit::{Context, Task};
use nocterm_session::{
    DirEntry, EntryKind, FileMetadata, RemoteFs,
    fs::path,
    local_fs::{CancelFlag, LocalFs, ScanDecision, ScanIssue, ScanPolicy, StatisticsAccumulator},
};
use parking_lot::Mutex;
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

/// Deeper subtrees are not entered.
const MAX_SCAN_DEPTH: usize = 256;
/// How often a running walk publishes its count.
const PUBLISH_EVERY: Duration = Duration::from_millis(150);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Statistics {
    pub files: u64,
    pub directories: u64,
    pub bytes: u64,
    pub complete: bool,
    pub inaccessible: u64,
    pub errors: Vec<String>,
    /// Folders not entered because their name is excluded.
    pub excluded: u64,
    /// Why the size was not counted at all.
    pub skipped: Option<Skip>,
}

pub(crate) use nocterm_session::local_fs::ScanSkip as Skip;
impl From<nocterm_session::local_fs::Statistics> for Statistics {
    fn from(value: nocterm_session::local_fs::Statistics) -> Self {
        Self {
            files: value.files,
            directories: value.directories,
            bytes: value.bytes,
            complete: value.complete,
            inaccessible: value.inaccessible,
            errors: value.errors.iter().map(ToString::to_string).collect(),
            excluded: value.excluded,
            skipped: value.skipped,
        }
    }
}
/// What a walk may enter, from the user's settings.
#[derive(Clone, Debug)]
pub(crate) struct Policy {
    excluded: Vec<String>,
    pub(crate) max_entries: usize,
}

impl Policy {
    pub(crate) fn remote(settings: &IndexingSettings) -> Self {
        Self {
            excluded: settings.excluded.clone(),
            max_entries: settings.max_remote_entries as usize,
        }
    }
}

/// Why counting `path` on this computer is skipped, if it is.
pub(crate) fn local_skip(
    path: &Path,
    home: Option<&Path>,
    settings: &IndexingSettings,
) -> Option<Skip> {
    nocterm_session::local_fs::local_skip(
        path,
        home,
        settings.local,
        settings.skip_home,
        settings.skip_root,
    )
}

/// Why counting `directory` on a server is skipped, if it is.
pub(crate) fn remote_skip(
    directory: &str,
    home: Option<&str>,
    settings: &IndexingSettings,
) -> Option<Skip> {
    nocterm_session::local_fs::remote_skip(
        directory,
        home,
        settings.remote,
        settings.skip_home,
        settings.skip_root,
    )
}

/// The statistics of a listing that is not walked: its own entries only.
pub(crate) fn shallow(kinds: impl Iterator<Item = EntryKind>, skipped: Skip) -> Statistics {
    nocterm_session::local_fs::Statistics::shallow(kinds, skipped).into()
}

/// The accepted count and its current walk, cancelled when replaced or dropped.
#[derive(Default)]
pub(crate) struct Counter {
    cancel: CancelFlag,
    task: Option<Task<()>>,
    shown: Statistics,
}

impl Counter {
    pub(crate) fn shown(&self) -> &Statistics {
        &self.shown
    }

    /// Cancels the old walk and starts a new listing with no count yet.
    pub(crate) fn restart(&mut self) -> CancelFlag {
        self.set(Statistics::default());
        self.cancel = CancelFlag::default();
        self.cancel.clone()
    }

    /// Shows statistics produced by a shallow listing without starting a walk.
    pub(crate) fn set(&mut self, statistics: Statistics) {
        self.cancel.cancel();
        self.task = None;
        self.shown = statistics;
    }

    pub(crate) fn apply(&mut self, statistics: Statistics) -> bool {
        if self.shown == statistics {
            return false;
        }
        self.shown = statistics;
        true
    }

    pub(crate) fn run<V: 'static, F: Future<Output = ()> + Send + 'static>(
        &mut self,
        scan: impl FnOnce(CancelFlag, Publisher) -> F + Send + 'static,
        mut apply: impl FnMut(&mut V, Statistics, &mut Context<V>) + 'static,
        cx: &Context<V>,
    ) {
        let (publisher, mut updates) = updates();
        let cancel = self.cancel.clone();
        let worker_cancel = cancel.clone();
        self.task = Some(cx.spawn(async move |view, cx| {
            let worker = cx
                .background_executor()
                .spawn(async move { scan(worker_cancel, publisher).await });
            while let Some(statistics) = updates.next().await {
                if cancel.is_cancelled()
                    || view
                        .update(cx, |view, cx| apply(view, statistics, cx))
                        .is_err()
                {
                    return;
                }
            }
            worker.await;
        }));
    }
}

impl Drop for Counter {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// The latest count and one outstanding wake. The sole sender closes when the walk exits.
pub(crate) struct Publisher {
    latest: Arc<Mutex<Statistics>>,
    wake: Mutex<mpsc::Sender<()>>,
}

impl Publisher {
    fn publish(&self, statistics: Statistics) {
        let mut latest = self.latest.lock();
        if *latest != statistics {
            *latest = statistics;
            drop(latest);
            let _ = self.wake.lock().try_send(());
        }
    }

    fn fail(&self, error: String) {
        let mut latest = self.latest.lock();
        record_error(&mut latest, error);
        latest.complete = true;
        drop(latest);
        let _ = self.wake.lock().try_send(());
    }
}

struct Updates {
    latest: Arc<Mutex<Statistics>>,
    wake: mpsc::Receiver<()>,
}

impl Updates {
    async fn next(&mut self) -> Option<Statistics> {
        self.wake.next().await?;
        Some(self.latest.lock().clone())
    }
}

fn updates() -> (Publisher, Updates) {
    // futures mpsc reserves one slot for its sole sender, even with a zero buffer.
    let (send, receive) = mpsc::channel(0);
    let latest = Arc::new(Mutex::new(Statistics::default()));
    let publisher = Publisher {
        latest: latest.clone(),
        wake: Mutex::new(send),
    };
    let updates = Updates {
        latest,
        wake: receive,
    };
    (publisher, updates)
}

fn record_error(result: &mut Statistics, error: String) {
    result.inaccessible += 1;
    if result.errors.len() < 12 {
        result.errors.push(error);
    }
}

pub(crate) fn scan_local(
    local: &dyn LocalFs,
    directory: &Path,
    indexing: &IndexingSettings,
    cancel: &CancelFlag,
    progress: &Publisher,
) {
    let policy = ScanPolicy::new(
        indexing
            .excluded
            .iter()
            .map(std::ffi::OsString::from)
            .collect(),
        indexing.max_local_entries as usize,
        MAX_SCAN_DEPTH,
    );
    let observe = |value: nocterm_session::local_fs::Statistics| progress.publish(value.into());
    match policy.and_then(|policy| local.scan(directory, &policy, cancel, &observe)) {
        Ok(value) => observe(value),
        Err(error) => progress.fail(error.to_string()),
    }
}

/// Counts the accepted root and reads each descendant once.
pub(crate) async fn scan_remote(
    fs: Arc<dyn RemoteFs>,
    root: String,
    root_entries: Arc<Vec<DirEntry>>,
    policy: Policy,
    cancel: CancelFlag,
    progress: Publisher,
) {
    if cancel.is_cancelled() {
        return;
    }
    let scan_policy = match ScanPolicy::new(
        policy
            .excluded
            .iter()
            .map(std::ffi::OsString::from)
            .collect(),
        policy.max_entries,
        MAX_SCAN_DEPTH,
    ) {
        Ok(policy) => policy,
        Err(error) => {
            progress.fail(error.to_string());
            return;
        }
    };
    let mut count = StatisticsAccumulator::new(scan_policy);
    let mut pending = vec![(root, 0usize)];
    let mut published = Instant::now();
    let mut listing = Some(root_entries);
    while let Some((directory, depth)) = pending.pop() {
        if cancel.is_cancelled() {
            return;
        }
        let accepted = listing.take();
        let loaded;
        let entries = if let Some(entries) = &accepted {
            entries.as_slice()
        } else {
            loaded = match fs.read_dir_for_walk(&directory).await {
                Ok(entries) => entries,
                Err(source) => {
                    count.record_issue(ScanIssue::Remote {
                        path: directory,
                        source,
                    });
                    continue;
                }
            };
            loaded.as_slice()
        };
        if !count_remote_entries(
            entries,
            &directory,
            depth,
            &mut count,
            &mut pending,
            &cancel,
        ) {
            break;
        }
        if cancel.is_cancelled() {
            return;
        }
        if published.elapsed() >= PUBLISH_EVERY {
            progress.publish(count.snapshot().into());
            published = Instant::now();
        }
    }
    if !cancel.is_cancelled() {
        progress.publish(count.finish().into());
    }
}

fn count_remote_entries(
    entries: &[DirEntry],
    directory: &str,
    depth: usize,
    count: &mut StatisticsAccumulator,
    pending: &mut Vec<(String, usize)>,
    cancel: &CancelFlag,
) -> bool {
    for entry in entries {
        if cancel.is_cancelled() {
            return false;
        }
        if entry.name == "." || entry.name == ".." {
            continue;
        }
        let metadata = FileMetadata {
            kind: entry.kind,
            is_symlink: entry.is_symlink,
            size: entry.size,
            permissions: None,
            uid: None,
            gid: None,
            modified: None,
        };
        match count.observe(
            &metadata,
            depth + 1,
            depth == 0,
            std::ffi::OsStr::new(&entry.name),
        ) {
            ScanDecision::Enter => pending.push((path::join(directory, &entry.name), depth + 1)),
            ScanDecision::Skip => {}
            ScanDecision::Stop => return false,
        }
    }
    true
}

pub(crate) fn bytes(value: u64) -> String {
    let (unit, scale) = if value >= 1 << 30 {
        ("GiB", (1u64 << 30) as f64)
    } else if value >= 1 << 20 {
        ("MiB", (1u64 << 20) as f64)
    } else if value >= 1 << 10 {
        ("KiB", (1u64 << 10) as f64)
    } else {
        return format!("{value} B");
    };
    format!("{:.1} {unit}", value as f64 / scale)
}

/// The footer line describing `statistics`.
pub(crate) fn summary(statistics: &Statistics) -> String {
    let mut line = format!(
        "{} files · {} folders",
        statistics.files, statistics.directories
    );
    match statistics.skipped {
        Some(skip) => {
            line.push_str(" · ");
            line.push_str(match skip {
                Skip::Disabled => "size not counted",
                Skip::Home => "home folder size not counted",
                Skip::Root => "file system root size not counted",
            });
        }
        None => {
            line.push_str(" · ");
            line.push_str(&bytes(statistics.bytes));
            if !statistics.complete {
                line.push_str(" · calculating…");
            }
            if statistics.excluded > 0 {
                line.push_str(&format!(" · {} excluded", statistics.excluded));
            }
            if statistics.inaccessible > 0 {
                line.push_str(" · incomplete");
            }
        }
    }
    line
}

#[cfg(test)]
mod tests;
