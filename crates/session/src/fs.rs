//! The remote file system, as far as nocterm browses it.

mod collect;
pub use collect::{DownloadReadError, read_bounded};

use futures::future::BoxFuture;

/// The result of a file system request, resolved off the calling thread.
pub type FsFuture<T> = BoxFuture<'static, Result<T, FsError>>;

/// A file system on the other end of a session.
pub trait RemoteFs: Send + Sync + 'static {
    /// Supported operations. Permission/connection errors still come from each
    /// request; an unavailable adapter leaves every optional capability false.
    fn capabilities(&self) -> FsCapabilities {
        FsCapabilities::default()
    }

    /// Detailed metadata of the path itself; final links are never followed.
    fn metadata(&self, _path: &str) -> FsFuture<FileMetadata> {
        Box::pin(async { Err(FsError::Unsupported("detailed file metadata".into())) })
    }

    /// Rename an entry without replacing an existing destination.
    fn rename(&self, _old: &str, _new: &str) -> FsFuture<()> {
        Box::pin(async { Err(FsError::Unsupported("file rename".into())) })
    }

    /// Unlink one file or link, without traversing the final link.
    fn remove_file(&self, _path: &str) -> FsFuture<()> {
        Box::pin(async { Err(FsError::Unsupported("file removal".into())) })
    }

    /// Remove one empty real directory. Recursive deletion belongs to callers.
    fn remove_dir(&self, _path: &str) -> FsFuture<()> {
        Box::pin(async { Err(FsError::Unsupported("directory removal".into())) })
    }

    /// Set POSIX permission bits, at most 0o7777. Final links are refused.
    /// Path-based protocols may still have an unavoidable server-side race
    /// between metadata verification and applying permissions.
    fn set_permissions(&self, _path: &str, _permissions: u32) -> FsFuture<()> {
        Box::pin(async { Err(FsError::Unsupported("file permissions".into())) })
    }

    /// The directory a new shell starts in, as an absolute path.
    fn home(&self) -> FsFuture<String>;

    /// The entries of a directory, without `.` and `..`, in no particular order.
    fn read_dir(&self, path: &str) -> FsFuture<Vec<DirEntry>>;

    /// The entries for a recursive walk that skips symbolic links. Link flags
    /// remain available, and kinds or sizes of link targets may be unresolved.
    fn read_dir_for_walk(&self, path: &str) -> FsFuture<Vec<DirEntry>> {
        self.read_dir(path)
    }

    /// Metadata for the path itself, without following its final symlink.
    fn stat(&self, _path: &str) -> FsFuture<Option<DirEntry>> {
        Box::pin(async { Err(FsError::Unsupported("file metadata".into())) })
    }

    /// Create a directory or accept an existing real directory.
    fn create_dir(&self, _path: &str) -> FsFuture<()> {
        Box::pin(async { Err(FsError::Unsupported("directory creation".into())) })
    }

    /// Start a staged upload. The final path is untouched until `finish`.
    fn upload(&self, _path: &str, _mode: UploadMode) -> FsFuture<Box<dyn RemoteUpload>> {
        Box::pin(async { Err(FsError::Unsupported("file upload".into())) })
    }

    /// Open a regular file for bounded streaming reads. Final symlinks and
    /// special files are rejected; closing or dropping releases its handle.
    fn download(&self, _path: &str) -> FsFuture<Box<dyn RemoteDownload>> {
        Box::pin(async { Err(FsError::Unsupported("file download".into())) })
    }
}

/// Optional operations advertised independently of a particular protocol.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FsCapabilities {
    pub metadata: bool,
    pub rename: bool,
    pub remove: bool,
    pub set_permissions: bool,
}

/// Metadata for one path, without changing the lightweight directory listing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMetadata {
    pub kind: EntryKind,
    pub is_symlink: bool,
    pub size: Option<u64>,
    /// POSIX permission bits, excluding the file type; absent when unsupported.
    pub permissions: Option<u32>,
    pub uid: Option<u32>,
    pub gid: Option<u32>,
    /// Modification time in UTC seconds since the Unix epoch.
    pub modified: Option<u64>,
}

/// Publication policy, independent of SFTP implementation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UploadMode {
    /// Fail if the destination exists; never silently replace a file.
    Create,
    /// Explicitly authorized atomic replacement, when the server supports it.
    Replace,
}

/// A streaming upload. Callers await each chunk for back-pressure.
/// Dropping it abandons the temporary file; implementations own cleanup.
pub trait RemoteUpload: Send + 'static {
    fn write(&mut self, bytes: Vec<u8>) -> FsFuture<()>;
    /// At most eight 32-KiB chunks. Adapters may pipeline acknowledgements;
    /// success means every chunk was acknowledged, never merely queued.
    fn write_batch(&mut self, chunks: Vec<Vec<u8>>) -> FsFuture<()> {
        if chunks.len() > 8 || chunks.iter().any(|chunk| chunk.len() > 32 * 1024) {
            return Box::pin(async {
                Err(FsError::Other("upload batch exceeds 8 × 32 KiB".into()))
            });
        }
        let writes: Vec<_> = chunks.into_iter().map(|chunk| self.write(chunk)).collect();
        Box::pin(async move {
            for write in writes {
                write.await?;
            }
            Ok(())
        })
    }
    /// Seal and publish the same stage under one leaf in its original parent.
    /// A Create collision retains the sealed stage for a bounded name retry.
    /// The mode stays fixed from upload admission; successful publication consumes
    /// the stage and subsequent writes/publications must fail. Dropping cancels it.
    fn publish_as(&mut self, name: String) -> FsFuture<String>;
    fn finish(self: Box<Self>) -> FsFuture<String>;
    fn cancel(self: Box<Self>) -> FsFuture<()>;
}

/// An empty read signals EOF. Implementations never return more than the
/// requested bound; callers close after EOF and drop on cancellation.
pub trait RemoteDownload: Send + 'static {
    fn read(&mut self, max_bytes: usize) -> FsFuture<Vec<u8>>;
    /// At most `count` (up to 8) consecutive chunks of at most `max_bytes` (up
    /// to 32 KiB). An empty vector is EOF and only the last chunk may be short.
    /// Adapters may pipeline the reads and return fewer chunks than requested;
    /// the default performs one read, so callers loop until an empty vector.
    fn read_batch(&mut self, max_bytes: usize, count: usize) -> FsFuture<Vec<Vec<u8>>> {
        if count == 0 || count > 8 || max_bytes > 32 * 1024 {
            return Box::pin(async {
                Err(FsError::Other("download batch exceeds 8 × 32 KiB".into()))
            });
        }
        let read = self.read(max_bytes);
        Box::pin(async move {
            let chunk = read.await?;
            Ok(if chunk.is_empty() {
                Vec::new()
            } else {
                vec![chunk]
            })
        })
    }
    fn close(self: Box<Self>) -> FsFuture<()>;
}

/// One entry of a remote directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    /// What the entry is, after following a symbolic link.
    pub kind: EntryKind,
    pub is_symlink: bool,
    /// Size in bytes, when the host reports one.
    pub size: Option<u64>,
}

/// What a directory entry is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Directory,
    File,
    /// A device, a socket, a link to nowhere: present, but not browsable.
    Other,
}

/// A file system request failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FsError {
    #[error(transparent)]
    Source(#[from] crate::ConnectionSourceError),
    #[error("the session is not connected")]
    NotConnected,
    #[error("{path}: permission denied")]
    PermissionDenied { path: String },
    #[error("{path}: no such file or directory")]
    NotFound { path: String },
    #[error("{path}: already exists")]
    AlreadyExists { path: String },
    #[error("the host does not offer file access: {0}")]
    Unsupported(String),
    #[error("{0}")]
    Other(String),
}

/// Operations on remote paths, which are always POSIX paths whatever the
/// local platform is.
pub fn valid_publication_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 1024
        && !matches!(name, "." | "..")
        && !name.contains(['/', '\0'])
}

pub mod path {
    /// `parent` with `name` appended.
    pub fn join(parent: &str, name: &str) -> String {
        let separator = !parent.ends_with('/');
        let mut path = String::with_capacity(parent.len() + name.len() + usize::from(separator));
        path.push_str(parent);
        if separator {
            path.push('/');
        }
        path.push_str(name);
        path
    }

    /// The directory containing `path`; the root is its own parent.
    pub fn parent(path: &str) -> &str {
        let trimmed = trim(path);
        match trimmed.rfind('/') {
            Some(0) | None => "/",
            Some(ix) => &trimmed[..ix],
        }
    }

    /// The last component of `path`; the root's name is `/`.
    pub fn file_name(path: &str) -> &str {
        let trimmed = trim(path);
        match trimmed.rfind('/') {
            _ if trimmed == "/" => "/",
            Some(ix) => &trimmed[ix + 1..],
            None => trimmed,
        }
    }

    /// Strips trailing slashes, keeping the root intact.
    fn trim(path: &str) -> &str {
        let trimmed = path.trim_end_matches('/');
        if trimmed.is_empty() { "/" } else { trimmed }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn joins_without_doubling_slashes() {
            assert_eq!(join("/", "etc"), "/etc");
            assert_eq!(join("/etc", "ssh"), "/etc/ssh");
            assert_eq!(join("/etc/", "ssh"), "/etc/ssh");
            assert_eq!(join("", "資料"), "/資料");
            assert_eq!(join("/etc", ""), "/etc/");
            assert_eq!(join("/data//", "/child"), "/data///child");
        }

        #[test]
        fn parent_stops_at_the_root() {
            assert_eq!(parent("/home/me/src"), "/home/me");
            assert_eq!(parent("/home/me/"), "/home");
            assert_eq!(parent("/home"), "/");
            assert_eq!(parent("/"), "/");
        }

        #[test]
        fn file_name_is_the_last_component() {
            assert_eq!(file_name("/home/me"), "me");
            assert_eq!(file_name("/home/me/"), "me");
            assert_eq!(file_name("/"), "/");
            assert_eq!(file_name("relative"), "relative");
        }
    }
}

#[cfg(test)]
mod optional_operations_tests {
    use super::*;
    struct ReadOnly;
    impl RemoteFs for ReadOnly {
        fn home(&self) -> FsFuture<String> {
            Box::pin(async { Ok("/".into()) })
        }
        fn read_dir(&self, _path: &str) -> FsFuture<Vec<DirEntry>> {
            Box::pin(async { Ok(Vec::new()) })
        }
    }
    #[test]
    fn existing_read_only_adapters_advertise_no_mutations_and_fail_explicitly() {
        let fs = ReadOnly;
        assert_eq!(fs.capabilities(), FsCapabilities::default());
        futures::executor::block_on(async {
            assert!(matches!(
                fs.metadata("/file").await,
                Err(FsError::Unsupported(_))
            ));
            for result in [
                fs.rename("/old", "/new").await,
                fs.remove_file("/file").await,
                fs.remove_dir("/dir").await,
                fs.set_permissions("/file", 0o600).await,
            ] {
                assert!(matches!(result, Err(FsError::Unsupported(_))));
            }
        });
    }
}
