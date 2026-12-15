use crate::directory::DirectoryCapability;
use nocterm_session::{EntryKind, local_fs::*};
use std::path::Path;

pub(crate) fn browse(
    path: &Path,
    limits: ListingLimits,
    cancel: &CancelFlag,
) -> LocalResult<LocalListing> {
    cancel.check()?;
    let directory = DirectoryCapability::browse(path)?;
    let mut cursor = directory.cursor()?;
    let mut entries = Vec::new();
    let mut name_bytes = 0usize;
    while let Some(name) = cursor.next()? {
        cancel.check()?;
        let metadata = directory
            .inspect(&name)?
            .ok_or_else(|| LocalFsError::NotFound(path.join(&name)))?;
        // Display-name memory is the same Explorer bound; native names stay exact.
        name_bytes = name_bytes.saturating_add(name.to_string_lossy().len());
        if entries.len() >= limits.entries() || name_bytes > limits.name_bytes() {
            return Err(LocalFsError::BoundExceeded("Explorer listing"));
        }
        let completion_directory = metadata.kind == EntryKind::Directory
            || metadata.is_symlink && directory.target_is_directory(&name);
        entries.push(LocalDirEntry {
            name,
            metadata,
            completion_directory,
        });
    }
    entries.sort_by_cached_key(|entry| {
        (
            entry.metadata.kind != EntryKind::Directory,
            entry.name.to_string_lossy().to_lowercase(),
            entry.name.clone(),
        )
    });
    Ok(LocalListing {
        directory: path.to_owned(),
        entries,
    })
}

#[cfg(target_os = "linux")]
pub(crate) fn browse_entries(
    path: &Path,
    limits: ListingLimits,
    cancel: &CancelFlag,
    purpose: BrowsePurpose,
) -> LocalResult<LocalEntries> {
    use rustix::fs::{AtFlags, statat};
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt as _};

    cancel.check()?;
    let directory = DirectoryCapability::browse(path)?;
    let cursor = crate::cursor::read_unix(&directory)?;
    let mut entries = Vec::new();
    let mut name_bytes = 0usize;
    let mut count = 0;
    for entry in cursor {
        let entry = entry.map_err(|error| LocalFsError::from_io(path, error.into()))?;
        let bytes = entry.file_name().to_bytes();
        if matches!(bytes, b"." | b"..") {
            continue;
        }
        cancel.check()?;
        let name = OsStr::from_bytes(bytes);
        // Reading directory records alone need not authorize looking up their names.
        if count == 0 {
            statat(directory.file(), c".", AtFlags::SYMLINK_NOFOLLOW)
                .map_err(|error| LocalFsError::from_io(path.join(name), error.into()))?;
        }
        let (kind, is_symlink) = entry_kind(&directory, name, entry.file_type())?;
        count += 1;
        name_bytes = name_bytes.saturating_add(name.to_string_lossy().len());
        if count > limits.entries() || name_bytes > limits.name_bytes() {
            return Err(LocalFsError::BoundExceeded("Explorer listing"));
        }
        let completion_directory = purpose != BrowsePurpose::Files
            && (kind == EntryKind::Directory || is_symlink && directory.target_is_directory(name));
        if purpose != BrowsePurpose::DirectoryCompletion || completion_directory {
            entries.push(LocalEntry {
                name: name.to_owned(),
                kind,
                is_symlink,
                completion_directory,
            });
        }
    }
    cancel.check()?;
    entries.sort_by_cached_key(|entry| {
        (
            entry.kind != EntryKind::Directory,
            entry.name.to_string_lossy().to_lowercase(),
            entry.name.clone(),
        )
    });
    cancel.check()?;
    Ok(LocalEntries {
        directory: path.to_owned(),
        entries,
    })
}

#[cfg(target_os = "linux")]
fn entry_kind(
    directory: &DirectoryCapability,
    name: &std::ffi::OsStr,
    kind: rustix::fs::FileType,
) -> LocalResult<(EntryKind, bool)> {
    use rustix::fs::FileType;
    Ok(match kind {
        FileType::Unknown => {
            let metadata = directory
                .inspect(name)?
                .ok_or_else(|| LocalFsError::NotFound(directory.path().join(name)))?;
            (metadata.kind, metadata.is_symlink)
        }
        FileType::Directory => (EntryKind::Directory, false),
        FileType::RegularFile => (EntryKind::File, false),
        FileType::Symlink => (EntryKind::Other, true),
        _ => (EntryKind::Other, false),
    })
}
