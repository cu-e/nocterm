use super::*;
use futures::FutureExt as _;
use nocterm_session::{DirEntry, FsError, FsFuture};
use std::collections::HashMap;

struct TreeFs(HashMap<&'static str, Vec<DirEntry>>);

impl RemoteFs for TreeFs {
    fn home(&self) -> FsFuture<String> {
        Box::pin(async { Ok("/home/u".into()) })
    }
    fn read_dir(&self, path: &str) -> FsFuture<Vec<DirEntry>> {
        let entries = self.0.get(path).cloned();
        Box::pin(async move { entries.ok_or_else(|| FsError::Other("denied".into())) })
    }
}

fn entry(name: &str, kind: EntryKind, size: u64) -> DirEntry {
    DirEntry {
        name: name.into(),
        kind,
        is_symlink: false,
        size: Some(size),
    }
}

fn walk(fs: TreeFs, root: &str, policy: Policy) -> Statistics {
    let fs = Arc::new(fs);
    let (path, rows) =
        futures::executor::block_on(crate::remote::listing(fs.clone(), Some(root.into()))).unwrap();
    let mut browser = crate::remote::Browser::default();
    let generation = browser.begin();
    assert!(browser.finish(generation, Ok((path, rows))));
    let (publisher, mut updates) = updates();
    futures::executor::block_on(async {
        scan_remote(
            fs,
            root.into(),
            browser.scan_entries(),
            policy,
            CancelFlag::default(),
            publisher,
        )
        .await;
        updates.next().await.unwrap()
    })
}

#[test]
fn remote_walk_sizes_nested_files_skips_excluded_and_links() {
    let mut link = entry("loop", EntryKind::Directory, 0);
    link.is_symlink = true;
    let fs = TreeFs(HashMap::from([
        (
            "/srv",
            vec![
                entry(".", EntryKind::Directory, 0),
                entry("a", EntryKind::File, 3),
                entry("app", EntryKind::Directory, 0),
                entry("node_modules", EntryKind::Directory, 0),
                entry("locked", EntryKind::Directory, 0),
                link,
            ],
        ),
        ("/srv/app", vec![entry("b", EntryKind::File, 5)]),
        (
            "/srv/node_modules",
            vec![entry("huge", EntryKind::File, 1 << 30)],
        ),
    ]));
    let statistics = walk(fs, "/srv", Policy::remote(&IndexingSettings::default()));
    assert_eq!(
        (statistics.files, statistics.directories, statistics.bytes),
        (1, 3, 8)
    );
    assert_eq!(statistics.excluded, 1);
    assert_eq!(statistics.inaccessible, 1, "the unreadable folder");
    assert!(statistics.complete);
}

#[test]
fn remote_walk_stops_at_the_entry_limit() {
    let many = (0..30)
        .map(|ix| entry(&format!("f{ix}"), EntryKind::File, 1))
        .collect();
    let mut policy = Policy::remote(&IndexingSettings::default());
    policy.max_entries = 10;
    let statistics = walk(TreeFs(HashMap::from([("/", many)])), "/", policy);
    assert_eq!(statistics.files, 10);
    assert!(statistics.errors[0].contains("statistics entries"));
    assert!(statistics.complete);
}

#[test]
fn remote_walk_applies_the_limit_in_server_order_despite_display_sorting() {
    let fs = TreeFs(HashMap::from([(
        "/srv",
        vec![
            entry("z", EntryKind::File, 7),
            entry("a", EntryKind::File, 11),
        ],
    )]));
    let mut policy = Policy::remote(&IndexingSettings::default());
    policy.max_entries = 1;
    let statistics = walk(fs, "/srv", policy);
    assert_eq!((statistics.files, statistics.bytes), (1, 7));
    assert!(statistics.errors[0].contains("statistics entries"));
}

#[test]
#[ignore = "manual timing of a remote listing and its recursive statistics"]
fn measure_remote_listing_and_root_statistics() {
    use std::io::Write as _;

    for count in [32, 32_768] {
        let entries: Vec<_> = (0..count)
            .rev()
            .map(|index| entry(&format!("Entry-{index:05}"), EntryKind::File, 7))
            .collect();
        let mut policy = Policy::remote(&IndexingSettings::default());
        policy.max_entries = count;
        let mut durations = Vec::new();
        for _ in 0..10 {
            let fs = TreeFs(HashMap::from([("/srv", entries.clone())]));
            let start = Instant::now();
            let statistics = walk(fs, "/srv", policy.clone());
            durations.push(start.elapsed());
            assert!(statistics.complete);
            assert!(statistics.errors.is_empty());
            assert_eq!(statistics.files, count as u64);
            assert_eq!(statistics.bytes, 7 * count as u64);
        }
        durations.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "{count} remote files, listing and scan p50={:?}, max={:?}",
            durations[durations.len() / 2],
            durations.last().unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn home_root_and_disabled_folders_are_not_counted() {
    let settings = IndexingSettings::default();
    let home = Path::new("/home/u");
    assert_eq!(local_skip(home, Some(home), &settings), Some(Skip::Home));
    assert_eq!(
        local_skip(Path::new("/"), Some(home), &settings),
        Some(Skip::Root)
    );
    assert_eq!(local_skip(&home.join("src"), Some(home), &settings), None);
    assert_eq!(
        remote_skip("/root/", Some("/root"), &settings),
        Some(Skip::Home)
    );
    assert_eq!(remote_skip("/", Some("/root"), &settings), Some(Skip::Root));
    assert_eq!(remote_skip("/etc", Some("/root"), &settings), None);
    let off = IndexingSettings {
        remote: false,
        skip_home: false,
        ..IndexingSettings::default()
    };
    assert_eq!(remote_skip("/etc", None, &off), Some(Skip::Disabled));
    assert_eq!(local_skip(home, Some(home), &off), None);
}

#[test]
fn shallow_statistics_count_only_the_listing_and_say_why() {
    let statistics = shallow(
        [EntryKind::File, EntryKind::Directory, EntryKind::Other].into_iter(),
        Skip::Home,
    );
    assert_eq!((statistics.files, statistics.directories), (1, 1));
    assert_eq!(
        summary(&statistics),
        "1 files · 1 folders · home folder size not counted"
    );
}

#[test]
fn counter_restart_cancels_the_previous_walk() {
    let mut counter = Counter::default();
    let first = counter.restart();
    assert!(counter.apply(Statistics {
        files: 4,
        ..Default::default()
    }));
    assert_eq!(counter.shown().files, 4);
    let second = counter.restart();
    assert!(first.is_cancelled());
    assert!(!second.is_cancelled());
    assert_eq!(counter.shown(), &Statistics::default());
    drop(counter);
    assert!(second.is_cancelled(), "dropping cancels");
}

#[test]
fn scan_publications_coalesce_and_finish_without_a_timer() {
    let (publisher, mut updates) = updates();
    assert!(updates.next().now_or_never().is_none());
    for files in 1..=1_000 {
        publisher.publish(Statistics {
            files,
            ..Default::default()
        });
    }
    let statistics = updates.next().now_or_never().unwrap().unwrap();
    assert_eq!(statistics.files, 1_000);
    assert!(updates.next().now_or_never().is_none());

    publisher.fail("unreadable folder".into());
    drop(publisher);
    let statistics = updates.next().now_or_never().unwrap().unwrap();
    assert_eq!(statistics.files, 1_000);
    assert_eq!(statistics.errors, ["unreadable folder"]);
    assert!(statistics.complete);
    assert_eq!(updates.next().now_or_never(), Some(None));
}
