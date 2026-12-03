//! The files of a plugin terminal: a [`RemoteFs`] whose every request the plugin answers.
//!
//! The file browser and an AI chat's file tools use it as they use a server's SFTP. Each
//! request becomes a `file-request` event for the plugin; its `terminals.files` effect is the
//! answer. Paths are checked before the plugin is asked, contents travel as base64 and are
//! bounded on both ways, and nothing here touches a file of this computer.

use std::sync::{Arc, Mutex, Weak};

use futures::channel::{mpsc, oneshot};
use nocterm_plugin_api::{
    base64,
    capability::files::{
        FileAnswer, FileEntry, FileFailure, FileOp, MAX_FILE_BYTES, MAX_FILE_REQUESTS,
    },
};
use nocterm_session::{
    DirEntry, EntryKind, FileMetadata, FsCapabilities, FsError, FsFuture, RemoteFs,
    fs::{RemoteDownload, RemoteUpload, UploadMode},
};

/// One request on its way to the plugin, with the place its answer goes.
pub(super) struct Asked {
    op: FileOp,
    reply: oneshot::Sender<FileAnswer>,
}

impl Asked {
    pub(super) fn into_parts(self) -> (FileOp, oneshot::Sender<FileAnswer>) {
        (self.op, self.reply)
    }
}

/// The file system of one plugin terminal. Cloning it shares the way to the plugin.
#[derive(Clone)]
pub(super) struct PluginFs {
    mailbox: Arc<Mutex<Mailbox>>,
}

struct Mailbox {
    sender: mpsc::Sender<Asked>,
    live: usize,
}

/// Releases admission when the caller receives an answer or drops its future.
struct Slot(Arc<Mutex<Mailbox>>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .live -= 1;
    }
}

impl PluginFs {
    pub(super) fn channel() -> (Self, mpsc::Receiver<Asked>) {
        // A futures mpsc sender has one reserved slot in addition to the buffer.
        let (sender, receiver) = mpsc::channel(MAX_FILE_REQUESTS - 1);
        let fs = Self {
            mailbox: Arc::new(Mutex::new(Mailbox { sender, live: 0 })),
        };
        (fs, receiver)
    }

    fn send(&self, asked: Asked) -> Result<Slot, FsError> {
        let over_limit =
            || FsError::Other("too many plugin file requests are waiting for an answer".into());
        let mut mailbox = self
            .mailbox
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if mailbox.sender.is_closed() {
            return Err(FsError::NotConnected);
        }
        if mailbox.live >= MAX_FILE_REQUESTS {
            return Err(over_limit());
        }
        mailbox.sender.try_send(asked).map_err(|error| {
            if error.is_full() {
                over_limit()
            } else {
                FsError::NotConnected
            }
        })?;
        mailbox.live += 1;
        Ok(Slot(self.mailbox.clone()))
    }

    /// Validates before enqueueing and keeps the slot through the reply.
    async fn ask(self, op: FileOp) -> Result<FileAnswer, FsError> {
        op.check().map_err(|error| {
            FsError::Other(format!("not a path the plugin is asked about: {error}"))
        })?;
        let (reply, answer) = oneshot::channel();
        let _slot = self.send(Asked { op, reply })?;
        answer
            .await
            .map_err(|_| FsError::Other("the plugin did not answer".into()))
    }

    fn request<T: Send + 'static>(
        &self,
        op: FileOp,
        path: &str,
        read: impl FnOnce(FileAnswer, &str) -> Result<T, FsError> + Send + 'static,
    ) -> FsFuture<T> {
        let (fs, path) = (self.clone(), path.to_owned());
        Box::pin(async move {
            match fs.ask(op).await? {
                FileAnswer::Failed(failure) => Err(failed(failure, &path)),
                answer => read(answer, &path),
            }
        })
    }

    fn done(&self, op: FileOp, path: &str) -> FsFuture<()> {
        self.request(op, path, |answer, _| match answer {
            FileAnswer::Done => Ok(()),
            _ => Err(unexpected()),
        })
    }
}

fn unexpected() -> FsError {
    FsError::Other("the plugin answered something else than was asked".into())
}

fn failed(failure: FileFailure, path: &str) -> FsError {
    let path = path.to_owned();
    match failure {
        FileFailure::NotFound => FsError::NotFound { path },
        FileFailure::PermissionDenied => FsError::PermissionDenied { path },
        FileFailure::AlreadyExists => FsError::AlreadyExists { path },
        FileFailure::Unsupported => FsError::Unsupported("this operation".into()),
        FileFailure::Other(reason) => FsError::Other(reason),
    }
}

fn entry(entry: FileEntry) -> DirEntry {
    DirEntry {
        kind: if entry.directory {
            EntryKind::Directory
        } else {
            EntryKind::File
        },
        name: entry.name,
        is_symlink: false,
        size: entry.size,
    }
}

impl RemoteFs for PluginFs {
    fn capabilities(&self) -> FsCapabilities {
        FsCapabilities {
            metadata: true,
            rename: true,
            remove: true,
            set_permissions: false,
        }
    }

    fn home(&self) -> FsFuture<String> {
        Box::pin(async { Ok(String::from("/")) })
    }

    fn read_dir(&self, path: &str) -> FsFuture<Vec<DirEntry>> {
        let op = FileOp::List {
            path: path.to_owned(),
        };
        self.request(op, path, |answer, _| match answer {
            FileAnswer::Listed(entries) => Ok(entries.into_iter().map(entry).collect()),
            _ => Err(unexpected()),
        })
    }

    fn stat(&self, path: &str) -> FsFuture<Option<DirEntry>> {
        let op = FileOp::Stat {
            path: path.to_owned(),
        };
        self.request(op, path, |answer, _| match answer {
            FileAnswer::Found(found) => Ok(found.map(entry)),
            _ => Err(unexpected()),
        })
    }

    fn metadata(&self, path: &str) -> FsFuture<FileMetadata> {
        let op = FileOp::Stat {
            path: path.to_owned(),
        };
        self.request(op, path, |answer, path| match answer {
            FileAnswer::Found(Some(found)) => Ok(FileMetadata {
                kind: if found.directory {
                    EntryKind::Directory
                } else {
                    EntryKind::File
                },
                is_symlink: false,
                size: found.size,
                permissions: None,
                uid: None,
                gid: None,
                modified: found.modified,
            }),
            FileAnswer::Found(None) => Err(FsError::NotFound {
                path: path.to_owned(),
            }),
            _ => Err(unexpected()),
        })
    }

    /// Creates the directory, or accepts one that is there already.
    fn create_dir(&self, path: &str) -> FsFuture<()> {
        let (fs, owned) = (self.clone(), path.to_owned());
        Box::pin(async move {
            let op = FileOp::CreateDir {
                path: owned.clone(),
            };
            match fs.clone().ask(op).await? {
                FileAnswer::Done => Ok(()),
                FileAnswer::Failed(FileFailure::AlreadyExists) => {
                    match fs
                        .ask(FileOp::Stat {
                            path: owned.clone(),
                        })
                        .await?
                    {
                        FileAnswer::Found(Some(found)) if found.directory => Ok(()),
                        _ => Err(FsError::AlreadyExists { path: owned }),
                    }
                }
                FileAnswer::Failed(failure) => Err(failed(failure, &owned)),
                _ => Err(unexpected()),
            }
        })
    }

    fn remove_file(&self, path: &str) -> FsFuture<()> {
        let op = FileOp::Remove {
            path: path.to_owned(),
            directory: false,
        };
        self.done(op, path)
    }

    fn remove_dir(&self, path: &str) -> FsFuture<()> {
        let op = FileOp::Remove {
            path: path.to_owned(),
            directory: true,
        };
        self.done(op, path)
    }

    fn rename(&self, old: &str, new: &str) -> FsFuture<()> {
        let op = FileOp::Rename {
            from: old.to_owned(),
            to: new.to_owned(),
        };
        self.done(op, old)
    }

    /// Reads the whole file, at most [`MAX_FILE_BYTES`], and serves it from memory.
    fn download(&self, path: &str) -> FsFuture<Box<dyn RemoteDownload>> {
        let op = FileOp::Read {
            path: path.to_owned(),
        };
        self.request(op, path, |answer, _| match answer {
            FileAnswer::Content(data) => {
                let bytes = base64::decode(&data).ok_or_else(unexpected)?;
                Ok(Box::new(Downloaded { bytes, at: 0 }) as Box<dyn RemoteDownload>)
            }
            _ => Err(unexpected()),
        })
    }

    /// Collects the file in memory, at most [`MAX_FILE_BYTES`], and writes it whole when it is
    /// finished: nothing reaches the plugin before.
    fn upload(&self, path: &str, mode: UploadMode) -> FsFuture<Box<dyn RemoteUpload>> {
        let upload = Upload {
            fs: self.clone(),
            path: path.to_owned(),
            create: mode == UploadMode::Create,
            contents: UploadContents::Writable(UploadBytes::Contiguous(Vec::new())),
        };
        Box::pin(async move { Ok(Box::new(upload) as Box<dyn RemoteUpload>) })
    }
}

/// A file read whole, handed out in the chunks the caller asks for.
struct Downloaded {
    bytes: Vec<u8>,
    at: usize,
}

impl RemoteDownload for Downloaded {
    fn read(&mut self, max_bytes: usize) -> FsFuture<Vec<u8>> {
        let end = self.bytes.len().min(self.at.saturating_add(max_bytes));
        let chunk = if self.at == 0 && end == self.bytes.len() {
            std::mem::take(&mut self.bytes)
        } else {
            let chunk = self.bytes[self.at..end].to_vec();
            if end == self.bytes.len() {
                self.bytes = Vec::new();
                self.at = 0;
            } else {
                self.at = end;
            }
            chunk
        };
        Box::pin(async move { Ok(chunk) })
    }

    fn close(self: Box<Self>) -> FsFuture<()> {
        Box::pin(async { Ok(()) })
    }
}

/// A file collected in memory and written whole when it is published.
struct Upload {
    fs: PluginFs,
    path: String,
    create: bool,
    contents: UploadContents,
}

/// Once sealed, only a definite Create collision returns the bytes for a name retry.
enum UploadContents {
    Writable(UploadBytes),
    Sealed(Arc<SealedBytes>),
}

type SealedBytes = Mutex<Option<UploadBytes>>;

/// Keep a bounded first batch in its original buffers until a later write needs them joined.
enum UploadBytes {
    Contiguous(Vec<u8>),
    Batch { chunks: Vec<Vec<u8>>, len: usize },
}

impl UploadBytes {
    fn len(&self) -> usize {
        match self {
            Self::Contiguous(bytes) => bytes.len(),
            Self::Batch { len, .. } => *len,
        }
    }

    fn into_contiguous(self) -> Vec<u8> {
        match self {
            Self::Contiguous(bytes) => bytes,
            Self::Batch { chunks, len } => {
                let mut bytes = Vec::with_capacity(len);
                for chunk in chunks {
                    bytes.extend_from_slice(&chunk);
                }
                bytes
            }
        }
    }

    fn contiguous(&mut self) -> &mut Vec<u8> {
        if matches!(self, Self::Batch { .. }) {
            let staged = std::mem::replace(self, Self::Contiguous(Vec::new()));
            *self = Self::Contiguous(staged.into_contiguous());
        }
        let Self::Contiguous(bytes) = self else {
            unreachable!()
        };
        bytes
    }
}

fn publish(
    fs: PluginFs,
    path: String,
    create: bool,
    bytes: UploadBytes,
    retry: Option<Weak<SealedBytes>>,
) -> FsFuture<String> {
    Box::pin(async move {
        // The detached operation may outlive its upload handle before it starts.
        if retry
            .as_ref()
            .is_some_and(|stage| stage.strong_count() == 0)
        {
            return Err(sealed_error());
        }
        let data = match &bytes {
            UploadBytes::Contiguous(bytes) => base64::encode(bytes),
            UploadBytes::Batch { chunks, .. } => base64::encode_segments(chunks),
        };
        let op = FileOp::Write {
            path: path.clone(),
            data,
            create,
        };
        let retained = retry.filter(|_| create).map(|retry| (retry, bytes));
        match fs.ask(op).await? {
            FileAnswer::Done => Ok(path),
            FileAnswer::Failed(failure) => {
                if matches!(failure, FileFailure::AlreadyExists)
                    && let Some((retry, bytes)) = retained
                    && let Some(retry) = retry.upgrade()
                {
                    *retry.lock().unwrap_or_else(|error| error.into_inner()) = Some(bytes);
                }
                Err(failed(failure, &path))
            }
            _ => Err(unexpected()),
        }
    })
}

fn sealed_error() -> FsError {
    FsError::Other("the upload is sealed or has already been published".into())
}

fn upload_size_error() -> FsError {
    FsError::Other(format!(
        "a plugin's files hold at most {} KiB",
        MAX_FILE_BYTES / 1024
    ))
}

fn append(contents: &mut Vec<u8>, bytes: Vec<u8>) {
    if contents.is_empty() && !bytes.is_empty() && bytes.capacity() <= MAX_FILE_BYTES {
        *contents = bytes;
    } else {
        contents.extend_from_slice(&bytes);
    }
}

impl RemoteUpload for Upload {
    fn write(&mut self, bytes: Vec<u8>) -> FsFuture<()> {
        let UploadContents::Writable(contents) = &mut self.contents else {
            return Box::pin(async { Err(sealed_error()) });
        };
        if bytes.len() > MAX_FILE_BYTES - contents.len() {
            return Box::pin(async { Err(upload_size_error()) });
        }
        append(contents.contiguous(), bytes);
        Box::pin(async { Ok(()) })
    }

    fn write_batch(&mut self, mut chunks: Vec<Vec<u8>>) -> FsFuture<()> {
        if chunks.is_empty() {
            return Box::pin(async { Ok(()) });
        }
        if chunks.len() > 8 || chunks.iter().any(|chunk| chunk.len() > 32 * 1024) {
            return Box::pin(async {
                Err(FsError::Other("upload batch exceeds 8 × 32 KiB".into()))
            });
        }
        let UploadContents::Writable(contents) = &mut self.contents else {
            return Box::pin(async { Err(sealed_error()) });
        };
        let additional = chunks.iter().map(Vec::len).sum::<usize>();
        if additional > MAX_FILE_BYTES - contents.len() {
            return Box::pin(async { Err(upload_size_error()) });
        }
        if let [chunk] = chunks.as_mut_slice() {
            append(contents.contiguous(), std::mem::take(chunk));
        } else if contents.len() == 0
            && chunks.capacity() <= 8
            && chunks
                .iter()
                .try_fold(0usize, |total, chunk| total.checked_add(chunk.capacity()))
                .is_some_and(|capacity| capacity <= MAX_FILE_BYTES)
        {
            *contents = UploadBytes::Batch {
                chunks,
                len: additional,
            };
        } else {
            let contents = contents.contiguous();
            contents.reserve_exact(additional);
            for chunk in chunks {
                contents.extend_from_slice(&chunk);
            }
        }
        Box::pin(async { Ok(()) })
    }

    fn publish_as(&mut self, name: String) -> FsFuture<String> {
        if !nocterm_session::fs::valid_publication_name(&name) {
            return Box::pin(async { Err(FsError::Other("not a file name".into())) });
        }
        let parent = nocterm_session::fs::path::parent(&self.path);
        let path = nocterm_session::fs::path::join(parent, &name);
        let (bytes, retry) = match &mut self.contents {
            UploadContents::Writable(contents) => {
                let bytes = std::mem::replace(contents, UploadBytes::Contiguous(Vec::new()));
                let retry = Arc::new(Mutex::new(None));
                let weak = Arc::downgrade(&retry);
                self.contents = UploadContents::Sealed(retry);
                (Some(bytes), weak)
            }
            UploadContents::Sealed(retry) => {
                let bytes = retry
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .take();
                (bytes, Arc::downgrade(retry))
            }
        };
        let Some(bytes) = bytes else {
            return Box::pin(async { Err(sealed_error()) });
        };
        publish(self.fs.clone(), path, self.create, bytes, Some(retry))
    }

    fn finish(self: Box<Self>) -> FsFuture<String> {
        let bytes = match self.contents {
            UploadContents::Writable(bytes) => Some(bytes),
            UploadContents::Sealed(retry) => retry
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .take(),
        };
        let Some(bytes) = bytes else {
            return Box::pin(async { Err(sealed_error()) });
        };
        publish(self.fs, self.path, self.create, bytes, None)
    }

    fn cancel(self: Box<Self>) -> FsFuture<()> {
        Box::pin(async { Ok(()) })
    }
}

#[cfg(test)]
mod tests;
