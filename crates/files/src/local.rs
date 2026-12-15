//! Presentation projection of native listings; native I/O belongs to the adapter.
pub(crate) use crate::statistics::bytes;
use nocterm_session::local_fs::{LocalEntries, LocalEntry};
use std::path::PathBuf;
pub(crate) const MAX_DIRECTORY_ENTRIES: usize = 100_000;
pub(crate) const MAX_DIRECTORY_NAME_BYTES: usize = 8 * 1024 * 1024;
#[derive(Default)]
pub(super) struct LocalRows {
    directory: PathBuf,
    entries: Vec<LocalEntry>,
}

impl From<LocalEntries> for LocalRows {
    fn from(listing: LocalEntries) -> Self {
        Self {
            directory: listing.directory,
            entries: listing.entries,
        }
    }
}

impl LocalRows {
    pub(super) fn entries(&self) -> &[LocalEntry] {
        &self.entries
    }

    pub(super) fn path(&self, entry: &LocalEntry) -> PathBuf {
        let mut path =
            PathBuf::with_capacity(self.directory.as_os_str().len() + entry.name.len() + 1);
        path.push(&self.directory);
        path.push(&entry.name);
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nocterm_session::{
        EntryKind,
        local_fs::{BrowsePurpose, LocalListing},
    };

    #[cfg(unix)]
    #[test]
    fn display_name_conversion_preserves_native_operation_identity() {
        use std::{ffi::OsString, os::unix::ffi::OsStringExt as _};

        let name = OsString::from_vec(b"name-\xff".to_vec());
        let directory = PathBuf::from("/root");
        let result = LocalRows::from(LocalEntries {
            directory: directory.clone(),
            entries: vec![LocalEntry {
                name: name.clone(),
                kind: EntryKind::File,
                is_symlink: false,
                completion_directory: false,
            }],
        });
        let entry = &result.entries()[0];
        assert_eq!(result.path(entry), directory.join(name));
        assert_eq!(entry.name.to_string_lossy(), "name-�");
    }

    #[test]
    #[ignore = "manual Explorer projection performance fixture"]
    fn measure_dense_local_listing_projection() {
        use nocterm_session::{FileMetadata, local_fs::LocalDirEntry};
        use std::{hint::black_box, io::Write as _, time::Instant};

        for count in [32, 2_048, 32_768, 100_000] {
            let directory = PathBuf::from("fixtures").join("dense-explorer-directory");
            let entries = (0..count)
                .map(|index| LocalDirEntry {
                    name: format!("entry-{index:06}").into(),
                    completion_directory: index % 8 == 0,
                    metadata: FileMetadata {
                        kind: if index % 8 == 0 {
                            EntryKind::Directory
                        } else {
                            EntryKind::File
                        },
                        is_symlink: false,
                        size: None,
                        permissions: None,
                        uid: None,
                        gid: None,
                        modified: None,
                    },
                })
                .collect();
            let listing = LocalListing {
                directory: directory.clone(),
                entries,
            };
            let start = Instant::now();
            let rows = black_box(LocalRows::from(
                black_box(listing).project(BrowsePurpose::Files),
            ));
            let projection = start.elapsed();
            let start = Instant::now();
            for entry in rows.entries().iter().take(32) {
                black_box((entry.name.to_string_lossy().into_owned(), rows.path(entry)));
            }
            let visible = start.elapsed();
            assert_eq!(rows.entries().len(), count);
            let last = rows.entries().last().unwrap();
            assert_eq!(
                rows.path(last),
                directory.join(format!("entry-{:06}", count - 1))
            );
            assert_eq!(rows.entries()[0].kind, EntryKind::Directory);
            writeln!(
                std::io::stdout().lock(),
                "{count} rows projected in {projection:?}, 32 visible rows in {visible:?}"
            )
            .unwrap();
        }
    }
}
