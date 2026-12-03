use nocterm_localfs::LocalFilesystem;
use nocterm_session::local_fs::{CancelFlag, LocalFs, ScanPolicy};

#[test]
fn counts_immediate_children_recursive_bytes_and_excludes_named_subtrees() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("node_modules/pkg")).unwrap();
    std::fs::create_dir(root.path().join("src")).unwrap();
    std::fs::write(root.path().join("a"), b"123").unwrap();
    std::fs::write(root.path().join("src/main"), b"45678").unwrap();
    std::fs::write(root.path().join("node_modules/pkg/ignored"), [0; 4096]).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.path(), root.path().join("cycle")).unwrap();
    let fs = LocalFilesystem::with_base(root.path().to_owned()).unwrap();
    let policy = ScanPolicy::new(vec!["node_modules".into()], 1000, 256).unwrap();
    let progress = std::sync::Mutex::new(Vec::new());
    let result = fs
        .scan(
            root.path(),
            &policy,
            &CancelFlag::default(),
            &|statistics| progress.lock().unwrap().push(statistics),
        )
        .unwrap();
    assert_eq!(
        (
            result.files,
            result.directories,
            result.bytes,
            result.excluded
        ),
        (1, 2, 8, 1)
    );
    assert!(result.complete);
    assert!(progress.lock().unwrap().last().unwrap().complete);
}

#[test]
fn canceled_missing_and_deep_scans_have_explicit_partial_results() {
    let root = tempfile::tempdir().unwrap();
    let fs = LocalFilesystem::with_base(root.path().to_owned()).unwrap();
    let policy = ScanPolicy::new(vec![], 1000, 2).unwrap();
    let cancel = CancelFlag::default();
    cancel.cancel();
    assert!(
        !fs.scan(root.path(), &policy, &cancel, &|_| {})
            .unwrap()
            .complete
    );
    let missing = fs
        .scan(
            &root.path().join("missing"),
            &policy,
            &CancelFlag::default(),
            &|_| {},
        )
        .unwrap();
    assert!(missing.complete);
    assert_eq!(missing.inaccessible, 1);
    std::fs::create_dir_all(root.path().join("a/b/c")).unwrap();
    std::fs::write(root.path().join("a/b/c/unvisited"), b"private").unwrap();
    let result = fs
        .scan(root.path(), &policy, &CancelFlag::default(), &|_| {})
        .unwrap();
    assert!(result.complete);
    assert_eq!(result.bytes, 0);
    assert_eq!(result.inaccessible, 1);
}

#[cfg(unix)]
#[test]
fn skipped_symlinks_cannot_bypass_the_entry_walk_limit() {
    let root = tempfile::tempdir().unwrap();
    for name in ["one", "two", "three"] {
        std::os::unix::fs::symlink(root.path(), root.path().join(name)).unwrap();
    }
    let fs = LocalFilesystem::with_base(root.path().to_owned()).unwrap();
    let result = fs
        .scan(
            root.path(),
            &ScanPolicy::new(vec![], 1, 256).unwrap(),
            &CancelFlag::default(),
            &|_| {},
        )
        .unwrap();
    assert_eq!((result.files, result.directories, result.bytes), (0, 0, 0));
    assert_eq!(result.inaccessible, 1);
    assert!(result.complete);
}

#[test]
#[ignore = "manual timing of native recursive directory statistics"]
fn measure_native_folder_statistics() {
    use std::{io::Write as _, time::Instant};

    for (count, nested) in [(32, false), (16_384, false), (16_384, true)] {
        let root = tempfile::tempdir().unwrap();
        let fs = LocalFilesystem::with_base(root.path().to_owned()).unwrap();
        let policy = ScanPolicy::new(vec![], 100_000, 256).unwrap();
        for index in 0..count {
            let directory = if nested {
                let path = root.path().join(format!("group-{}", index / 256));
                if index % 256 == 0 {
                    std::fs::create_dir(&path).unwrap();
                }
                path
            } else {
                root.path().to_owned()
            };
            std::fs::write(directory.join(format!("file-{index:05}")), b"x").unwrap();
        }

        let mut elapsed = Vec::new();
        for _ in 0..10 {
            let start = Instant::now();
            let result = fs
                .scan(root.path(), &policy, &CancelFlag::default(), &|_| {})
                .unwrap();
            elapsed.push(start.elapsed());
            assert!(result.complete);
            assert!(result.errors.is_empty());
            let (files, directories) = if nested { (0, count / 256) } else { (count, 0) };
            assert_eq!(
                (result.files, result.directories, result.bytes),
                (files, directories, count)
            );
        }
        elapsed.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "{count} files, nested={nested}, scan p50={:?}, max={:?}",
            elapsed[elapsed.len() / 2],
            elapsed.last().unwrap(),
        )
        .unwrap();
    }
}
