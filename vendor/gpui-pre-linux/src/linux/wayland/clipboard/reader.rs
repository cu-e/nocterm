// Modified by Nocterm contributors; see NOCTERM_PATCH.md. Licensed under Apache-2.0.
//! Read a selected Wayland offer on demand without occupying the window loop.

use std::{
    cell::{Cell, RefCell},
    fs::File,
    io,
    os::fd::{AsFd, OwnedFd},
    rc::Rc,
    time::Instant,
};

use gpui::{
    BackgroundExecutor, ClipboardEntry, ClipboardItem, ClipboardReadError, ForegroundExecutor,
    Image, ImageFormat, Task, hash,
};
use smol::{Async, Timer, future, io::AsyncReadExt as _};
use strum::IntoEnumIterator as _;
use wayland_backend::client::WaylandError;
use wayland_client::{Connection, Proxy as _, protocol::wl_data_offer::WlDataOffer};

use super::{ALLOWED_TEXT_MIME_TYPES, DataOffer, PIPE_READ_TIMEOUT, ReceiveData as _};

pub(super) type ClipboardRead = Result<Option<ClipboardItem>, ClipboardReadError>;

const MAX_PENDING_READS: u8 = 4;
const MAX_SELECTION_BYTES: usize = 16 * 1024 * 1024;

#[derive(Default)]
pub(super) struct ReadLimit(Rc<Cell<u8>>);

struct ReadPermit(Rc<Cell<u8>>);

impl ReadLimit {
    fn enter(&self) -> Option<ReadPermit> {
        let count = self.0.get();
        if count == MAX_PENDING_READS {
            return None;
        }
        self.0.set(count + 1);
        Some(ReadPermit(self.0.clone()))
    }
}

impl Drop for ReadPermit {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

pub(super) struct ExternalSelection {
    offer: DataOffer<WlDataOffer>,
    cached: RefCell<Option<ClipboardItem>>,
}

impl ExternalSelection {
    pub(super) fn new(offer: DataOffer<WlDataOffer>) -> Self {
        Self {
            offer,
            cached: RefCell::default(),
        }
    }

    pub(super) fn offer(&self) -> &DataOffer<WlDataOffer> {
        &self.offer
    }

    pub(super) fn cached(&self) -> Option<ClipboardItem> {
        self.cached.borrow().clone()
    }

    pub(super) fn cache(&self, item: ClipboardItem) {
        *self.cached.borrow_mut() = Some(item);
    }

    pub(super) fn read_async(
        self: &Rc<Self>,
        connection: &Connection,
        foreground: &ForegroundExecutor,
        background: &BackgroundExecutor,
        limit: &ReadLimit,
    ) -> Task<ClipboardRead> {
        let mut formats = self.formats().into_iter();
        let Some(first) = formats.next() else {
            return Task::ready(Ok(None));
        };
        let Some(permit) = limit.enter() else {
            return Task::ready(Err(ClipboardReadError::Unavailable));
        };
        // Send before yielding so the request belongs to the offer at the time of the action.
        let Ok(pipe) = self.request(connection, &first) else {
            return Task::ready(Err(ClipboardReadError::Unavailable));
        };

        let weak = Rc::downgrade(self);
        let connection = connection.clone();
        let background = background.clone();
        let deadline = Instant::now() + PIPE_READ_TIMEOUT;
        foreground.spawn(async move {
            let _permit = permit;
            let mut transfer = (pipe, first);
            loop {
                let (pipe, format) = transfer;
                let result = background
                    .spawn(async move {
                        let bytes = read_pipe(pipe, deadline, MAX_SELECTION_BYTES).await?;
                        let item = format.decode(bytes)?;
                        Ok::<_, ClipboardReadError>((item.clone(), item))
                    })
                    .await;
                let error = match result {
                    Ok((cached, item)) => {
                        if let Some(selection) = weak.upgrade() {
                            selection.cache(cached);
                        }
                        return Ok(Some(item));
                    }
                    Err(error) => error,
                };
                let Some(selection) = weak
                    .upgrade()
                    .filter(|selection| selection.offer.inner.is_alive())
                else {
                    return Err(error);
                };
                let Some(format) = formats.next().filter(|_| Instant::now() < deadline) else {
                    return Err(error);
                };
                transfer = (selection.request(&connection, &format)?, format);
            }
        })
    }

    fn formats(&self) -> Vec<Format> {
        let text = self
            .offer
            .mime_types
            .iter()
            .find(|mime| ALLOWED_TEXT_MIME_TYPES.contains(&mime.as_str()))
            .map(|mime| Format::Text(mime.clone()));
        text.into_iter()
            .chain(
                ImageFormat::iter()
                    .filter(|format| self.offer.has_mime_type(format.mime_type()))
                    .map(Format::Image),
            )
            .collect()
    }

    fn request(
        &self,
        connection: &Connection,
        format: &Format,
    ) -> Result<OwnedFd, ClipboardReadError> {
        let (reader, writer) = io::pipe().map_err(read_error)?;
        self.offer
            .inner
            .receive_data(format.mime().to_string(), writer.as_fd());
        drop(writer);
        match connection.flush() {
            Ok(()) => {}
            // The owning Wayland event source flushes queued requests as well.
            Err(WaylandError::Io(err)) if err.kind() == io::ErrorKind::WouldBlock => {}
            Err(error) => {
                log::debug!("could not send clipboard request: {error}");
                return Err(ClipboardReadError::Unavailable);
            }
        }
        Ok(reader.into())
    }
}

enum Format {
    Text(String),
    Image(ImageFormat),
}

impl Format {
    fn mime(&self) -> &str {
        match self {
            Self::Text(mime) => mime,
            Self::Image(format) => format.mime_type(),
        }
    }

    fn decode(self, bytes: Vec<u8>) -> Result<ClipboardItem, ClipboardReadError> {
        match self {
            Self::Text(_) => {
                let text =
                    String::from_utf8(bytes).map_err(|_| ClipboardReadError::UnsupportedContent)?;
                let text = if text.contains("\r\n") {
                    text.replace("\r\n", "\n")
                } else {
                    text
                };
                Ok(ClipboardItem::new_string(text))
            }
            Self::Image(format) => {
                let id = hash(&bytes);
                Ok(ClipboardItem {
                    entries: vec![ClipboardEntry::Image(Image { format, bytes, id })],
                })
            }
        }
    }
}

async fn read_pipe(
    pipe: OwnedFd,
    deadline: Instant,
    max_bytes: usize,
) -> Result<Vec<u8>, ClipboardReadError> {
    let read = async move {
        let mut reader = Async::new(File::from(pipe)).map_err(read_error)?;
        let mut buffer = Vec::new();
        let mut chunk = [0; 8192];
        loop {
            let count = reader.read(&mut chunk).await.map_err(read_error)?;
            if count == 0 {
                return Ok(buffer);
            }
            if count > max_bytes - buffer.len() {
                return Err(ClipboardReadError::UnsupportedContent);
            }
            let next_len = buffer.len() + count;
            if next_len > buffer.capacity() {
                let capacity = (2 * buffer.capacity()).max(next_len).min(max_bytes);
                buffer.reserve_exact(capacity - buffer.len());
            }
            buffer.extend_from_slice(&chunk[..count]);
        }
    };
    future::race(
        async {
            Timer::at(deadline).await;
            Err(ClipboardReadError::Unavailable)
        },
        read,
    )
    .await
}

fn read_error(error: io::Error) -> ClipboardReadError {
    log::debug!("error reading the selection pipe: {error}");
    ClipboardReadError::Unavailable
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write as _, thread, time::Duration};

    #[test]
    fn unrelated_work_runs_before_a_waiting_selection_is_delivered() {
        let (reader, mut writer) = io::pipe().unwrap();
        let (release, waiting) = std::sync::mpsc::channel();
        let expected = "á 🌙 clipboard history\n".repeat(140_000).into_bytes();
        let payload = expected.clone();
        let writer = thread::spawn(move || {
            let responsive = waiting.recv_timeout(Duration::from_secs(2)).is_ok();
            writer.write_all(&payload).unwrap();
            responsive
        });

        let deadline = Instant::now() + Duration::from_secs(4);
        let (result, ()) = smol::block_on(future::zip(
            read_pipe(reader.into(), deadline, MAX_SELECTION_BYTES),
            async {
                Timer::after(Duration::from_millis(20)).await;
                release.send(()).ok();
            },
        ));
        assert!(writer.join().unwrap());
        assert_eq!(result.unwrap(), expected);
    }

    #[test]
    fn byte_limit_and_timeout_release_the_pipe() {
        for (limit, expected) in [
            (4, ClipboardReadError::UnsupportedContent),
            (10, ClipboardReadError::Unavailable),
        ] {
            let (reader, mut writer) = io::pipe().unwrap();
            writer.write_all(b"12345").unwrap();
            let deadline = Instant::now() + Duration::from_millis(40);
            let error = smol::block_on(read_pipe(reader.into(), deadline, limit)).unwrap_err();
            assert_eq!(error, expected);
            assert_eq!(
                writer.write(b"6").unwrap_err().kind(),
                io::ErrorKind::BrokenPipe
            );
        }
    }

    #[test]
    fn dropping_an_unfinished_read_releases_the_pipe() {
        let (reader, mut writer) = io::pipe().unwrap();
        let deadline = Instant::now() + Duration::from_secs(4);
        smol::block_on(future::race(
            async { assert!(read_pipe(reader.into(), deadline, 10).await.is_ok()) },
            async {
                Timer::after(Duration::from_millis(20)).await;
            },
        ));
        assert_eq!(
            writer.write(b"x").unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
    }

    #[test]
    fn selection_text_preserves_utf8_and_normalizes_crlf() {
        let text = Format::Text(ALLOWED_TEXT_MIME_TYPES[0].into())
            .decode("á\r\n🌙\r".as_bytes().to_vec())
            .unwrap();
        assert_eq!(text.text().as_deref(), Some("á\n🌙\r"));
    }
}
