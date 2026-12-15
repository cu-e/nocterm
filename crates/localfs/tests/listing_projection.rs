use nocterm_localfs::LocalFilesystem;
use nocterm_session::local_fs::{BrowsePurpose, CancelFlag, ListingLimits, LocalFs, LocalFsError};
use std::{fs, path::Path};

const PURPOSES: [BrowsePurpose; 3] = [
    BrowsePurpose::Files,
    BrowsePurpose::DirectoryCompletion,
    BrowsePurpose::PathCompletion,
];

#[test]
fn projected_listings_keep_native_order_and_charge_skipped_names_to_both_bounds() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("Beta")).unwrap();
    fs::create_dir(root.path().join("alpha")).unwrap();
    fs::write(root.path().join("long-regular-file"), b"content").unwrap();
    let fs = LocalFilesystem::with_base(root.path().to_owned()).unwrap();

    for purpose in PURPOSES {
        let relative = Path::new(".");
        let cancel = CancelFlag::default();
        let complete = fs.browse(relative, Default::default(), &cancel).unwrap();
        let projected = fs
            .browse_entries(relative, Default::default(), &cancel, purpose)
            .unwrap();
        assert_eq!(projected, complete.project(purpose));
        assert_eq!(projected.entries[0].name, "alpha");
        assert_eq!(projected.entries[1].name, "Beta");
        for limits in [
            ListingLimits::new(2, 100).unwrap(),
            ListingLimits::new(3, 9).unwrap(),
        ] {
            assert!(matches!(
                fs.browse_entries(relative, limits, &cancel, purpose),
                Err(LocalFsError::BoundExceeded(_))
            ));
        }
        assert!(matches!(
            fs.browse_entries(Path::new("missing"), Default::default(), &cancel, purpose),
            Err(LocalFsError::NotFound(_))
        ));
        assert!(
            fs.browse_entries(
                Path::new("long-regular-file"),
                Default::default(),
                &cancel,
                purpose,
            )
            .is_err()
        );
        cancel.cancel();
        assert!(matches!(
            fs.browse_entries(relative, Default::default(), &cancel, purpose),
            Err(LocalFsError::Cancelled)
        ));
    }
}

#[cfg(unix)]
#[test]
fn projected_listings_keep_link_identity_and_complete_only_directory_targets() {
    use std::{
        ffi::OsStr,
        os::unix::{ffi::OsStrExt as _, fs::symlink},
    };

    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("folder");
    let non_utf8 = OsStr::from_bytes(b"native-\xff");
    fs::create_dir(&folder).unwrap();
    fs::create_dir(root.path().join(non_utf8)).unwrap();
    fs::write(folder.join("file"), b"").unwrap();
    symlink("folder", root.path().join("a-directory-link")).unwrap();
    symlink("folder/file", root.path().join("b-file-link")).unwrap();
    symlink("missing", root.path().join("c-dangling")).unwrap();
    let fs = LocalFilesystem::with_base(root.path().to_owned()).unwrap();
    let cancel = CancelFlag::default();
    let relative = Path::new("a-directory-link/..");
    let complete = fs.browse(relative, Default::default(), &cancel).unwrap();

    for purpose in PURPOSES {
        let projected = fs
            .browse_entries(relative, Default::default(), &cancel, purpose)
            .unwrap();
        assert_eq!(projected.directory, root.path().join(relative));
        assert_eq!(projected.entries[1].name, non_utf8);
        assert_eq!(projected.entries[2].name, "a-directory-link");
        assert!(projected.entries[2].is_symlink);
        assert_eq!(
            projected.entries.len(),
            if purpose == BrowsePurpose::DirectoryCompletion {
                3
            } else {
                5
            }
        );
        if purpose == BrowsePurpose::PathCompletion {
            assert!(projected.entries[2].completion_directory);
            assert!(!projected.entries[3].completion_directory);
            assert!(!projected.entries[4].completion_directory);
        }
        assert_eq!(
            projected.entries,
            fs.browse(relative, Default::default(), &cancel)
                .unwrap()
                .project(purpose)
                .entries
        );
    }
    assert!(fs.open_directory(Path::new("a-directory-link")).is_err());
    assert_eq!(complete.entries.len(), 5);
}

#[cfg(unix)]
#[test]
fn projected_listings_preserve_typed_directory_access_denials() {
    use std::os::unix::fs::PermissionsExt as _;

    let root = tempfile::tempdir().unwrap();
    let target = root.path().join("private");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("file"), b"").unwrap();
    let fs = LocalFilesystem::with_base(root.path().to_owned()).unwrap();
    let cancel = CancelFlag::default();

    for mode in [0o400, 0o100] {
        fs::set_permissions(&target, fs::Permissions::from_mode(mode)).unwrap();
        let complete = fs.browse(&target, Default::default(), &cancel);
        let actual = PURPOSES
            .map(|purpose| fs.browse_entries(&target, Default::default(), &cancel, purpose));
        fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).unwrap();
        for (purpose, actual) in PURPOSES.into_iter().zip(actual) {
            match &complete {
                Err(LocalFsError::PermissionDenied(_)) => {
                    assert!(matches!(actual, Err(LocalFsError::PermissionDenied(_))));
                }
                // A test running as root can still access the fixture.
                Ok(complete) => assert_eq!(actual.unwrap(), complete.clone().project(purpose)),
                Err(error) => panic!("unexpected full-listing failure: {error}"),
            }
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "manual native directory enumeration performance fixture"]
fn measure_full_metadata_and_projected_native_listings() {
    use std::{hint::black_box, io::Write as _, time::Instant};

    let root = tempfile::tempdir().unwrap();
    let fs = LocalFilesystem::with_base(root.path().to_owned()).unwrap();
    let cancel = CancelFlag::default();
    for (count, directory_period) in [(32, 8), (2_048, 8), (32_768, 64), (32_768, 4)] {
        let workload = root.path().join(format!("{count}-{directory_period}"));
        seed_workload(&workload, count, directory_period);
        for purpose in PURPOSES {
            let full = || {
                fs.browse(&workload, Default::default(), &cancel)
                    .unwrap()
                    .project(purpose)
            };
            let projected = || {
                fs.browse_entries(&workload, Default::default(), &cancel, purpose)
                    .unwrap()
            };
            let expected = full();
            assert_eq!(projected(), expected);
            for pair in 0..12 {
                for offset in 0..2 {
                    let before = (pair + offset) % 2 == 0;
                    let start = Instant::now();
                    let result = black_box(if before { full() } else { projected() });
                    let elapsed = start.elapsed().as_nanos();
                    assert_eq!(result, expected);
                    writeln!(
                        std::io::stdout().lock(),
                        "{count} {directory_period} {purpose:?} {before} {elapsed}"
                    )
                    .unwrap();
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn seed_workload(directory: &Path, count: usize, period: usize) {
    use std::os::unix::fs::symlink;

    fs::create_dir(directory).unwrap();
    for index in 0..count {
        let prefix = if index % 2 == 0 { "Entry" } else { "entry" };
        let path = directory.join(format!("{prefix}-{index:06}"));
        match index % period {
            0 => fs::create_dir(path).unwrap(),
            1 => symlink("Entry-000000", path).unwrap(),
            _ => fs::write(path, b"").unwrap(),
        }
    }
}
