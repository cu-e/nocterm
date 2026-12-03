// Modified by Nocterm contributors; see NOCTERM_PATCH.md. Licensed under Apache-2.0.
use std::{
    fs::File,
    io::{self, ErrorKind, Write},
    os::fd::{AsRawFd, BorrowedFd, OwnedFd},
    rc::Rc,
};

use calloop::{Interest, LoopHandle, Mode, PostAction, generic::Generic};
use filedescriptor::Pipe;
use strum::IntoEnumIterator;
use wayland_client::{Connection, protocol::wl_data_offer::WlDataOffer};
use wayland_protocols::wp::primary_selection::zv1::client::zwp_primary_selection_offer_v1::ZwpPrimarySelectionOfferV1;

use crate::linux::{
    WaylandClientStatePtr,
    platform::{PIPE_READ_TIMEOUT, read_fd_with_timeout},
};
use gpui::{
    BackgroundExecutor, ClipboardEntry, ClipboardItem, ForegroundExecutor, Image, ImageFormat,
    Task, hash,
};

mod reader;
use reader::{ClipboardRead, ExternalSelection, ReadLimit};

/// Text mime types that we'll offer to other programs.
pub(crate) const TEXT_MIME_TYPES: [&str; 3] =
    ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];
pub(crate) const FILE_LIST_MIME_TYPE: &str = "text/uri-list";

/// Text mime types that we'll accept from other programs.
pub(crate) const ALLOWED_TEXT_MIME_TYPES: [&str; 2] = ["text/plain;charset=utf-8", "UTF8_STRING"];

pub(crate) struct Clipboard {
    connection: Connection,
    loop_handle: LoopHandle<'static, WaylandClientStatePtr>,
    self_mime: String,

    // Internal clipboard
    contents: Option<Rc<ClipboardItem>>,
    primary_contents: Option<Rc<ClipboardItem>>,

    // External clipboard
    external: Option<Rc<ExternalSelection>>,
    read_limit: ReadLimit,
    cached_primary_read: Option<ClipboardItem>,
    current_primary_offer: Option<DataOffer<ZwpPrimarySelectionOfferV1>>,
}

pub(crate) trait ReceiveData {
    fn receive_data(&self, mime_type: String, fd: BorrowedFd<'_>);
}

impl ReceiveData for WlDataOffer {
    fn receive_data(&self, mime_type: String, fd: BorrowedFd<'_>) {
        self.receive(mime_type, fd);
    }
}

impl ReceiveData for ZwpPrimarySelectionOfferV1 {
    fn receive_data(&self, mime_type: String, fd: BorrowedFd<'_>) {
        self.receive(mime_type, fd);
    }
}

#[derive(Clone, Debug)]
/// Wrapper for `WlDataOffer` and `ZwpPrimarySelectionOfferV1`, used to help track mime types.
pub(crate) struct DataOffer<T: ReceiveData> {
    pub inner: T,
    mime_types: Vec<String>,
}

impl<T: ReceiveData> DataOffer<T> {
    pub fn new(offer: T) -> Self {
        Self {
            inner: offer,
            mime_types: Vec::new(),
        }
    }

    pub fn add_mime_type(&mut self, mime_type: String) {
        self.mime_types.push(mime_type)
    }

    fn has_mime_type(&self, mime_type: &str) -> bool {
        self.mime_types.iter().any(|t| t == mime_type)
    }

    fn read_bytes(&self, connection: &Connection, mime_type: &str) -> Option<Vec<u8>> {
        let pipe = Pipe::new().unwrap();
        self.inner.receive_data(mime_type.to_string(), unsafe {
            BorrowedFd::borrow_raw(pipe.write.as_raw_fd())
        });
        let fd = pipe.read;
        drop(pipe.write);

        connection.flush().unwrap();

        match read_fd_with_timeout(fd, PIPE_READ_TIMEOUT) {
            Ok(bytes) => Some(bytes),
            Err(err) => {
                log::error!("error reading clipboard pipe: {err:?}");
                None
            }
        }
    }

    fn read_text(&self, connection: &Connection) -> Option<ClipboardItem> {
        let mime_type = self.mime_types.iter().find(|&mime_type| {
            ALLOWED_TEXT_MIME_TYPES
                .iter()
                .any(|&allowed| allowed == mime_type)
        })?;
        let bytes = self.read_bytes(connection, mime_type)?;
        let text_content = match String::from_utf8(bytes) {
            Ok(content) => content,
            Err(e) => {
                log::error!("Failed to convert clipboard content to UTF-8: {}", e);
                return None;
            }
        };

        // Normalize the text to unix line endings, otherwise
        // copying from eg: firefox inserts a lot of blank
        // lines, and that is super annoying.
        let result = text_content.replace("\r\n", "\n");
        Some(ClipboardItem::new_string(result))
    }

    fn read_image(&self, connection: &Connection) -> Option<ClipboardItem> {
        for format in ImageFormat::iter() {
            let mime_type = format.mime_type();
            if !self.has_mime_type(mime_type) {
                continue;
            }

            if let Some(bytes) = self.read_bytes(connection, mime_type) {
                let id = hash(&bytes);
                return Some(ClipboardItem {
                    entries: vec![ClipboardEntry::Image(Image { format, bytes, id })],
                });
            }
        }
        None
    }
}

impl Clipboard {
    pub fn new(
        connection: Connection,
        loop_handle: LoopHandle<'static, WaylandClientStatePtr>,
    ) -> Self {
        Self {
            connection,
            loop_handle,
            self_mime: format!("pid/{}", std::process::id()),

            contents: None,
            primary_contents: None,

            external: None,
            read_limit: ReadLimit::default(),
            cached_primary_read: None,
            current_primary_offer: None,
        }
    }

    pub fn set(&mut self, item: ClipboardItem) {
        self.contents = Some(Rc::new(item));
    }

    pub fn set_primary(&mut self, item: ClipboardItem) {
        self.primary_contents = Some(Rc::new(item));
    }

    pub fn set_offer(&mut self, data_offer: Option<DataOffer<WlDataOffer>>) {
        self.external = data_offer.map(|offer| Rc::new(ExternalSelection::new(offer)));
    }

    pub fn set_primary_offer(&mut self, data_offer: Option<DataOffer<ZwpPrimarySelectionOfferV1>>) {
        self.cached_primary_read = None;
        self.current_primary_offer = data_offer;
    }

    pub fn self_mime(&self) -> String {
        self.self_mime.clone()
    }

    pub fn send(&self, _mime_type: String, fd: OwnedFd) {
        self.send_text(fd, self.contents.as_ref());
    }

    pub fn send_primary(&self, _mime_type: String, fd: OwnedFd) {
        self.send_text(fd, self.primary_contents.as_ref());
    }

    fn send_text(&self, fd: OwnedFd, item: Option<&Rc<ClipboardItem>>) {
        if let Some(payload) = item.and_then(TransferPayload::text) {
            self.send_payload(fd, payload);
        }
    }

    fn immediate_read(&self) -> Option<Option<ClipboardItem>> {
        let Some(selection) = &self.external else {
            return Some(None);
        };
        if selection.offer().has_mime_type(&self.self_mime) {
            return Some(self.contents.as_deref().cloned());
        }
        selection.cached().map(Some)
    }

    pub fn read(&self) -> Option<ClipboardItem> {
        if let Some(item) = self.immediate_read() {
            return item;
        }
        let selection = self.external.as_ref()?;
        let item = selection
            .offer()
            .read_text(&self.connection)
            .or_else(|| selection.offer().read_image(&self.connection))?;
        selection.cache(item.clone());
        Some(item)
    }

    pub fn read_async(
        &self,
        foreground: &ForegroundExecutor,
        background: &BackgroundExecutor,
    ) -> Task<ClipboardRead> {
        if let Some(item) = self.immediate_read() {
            return Task::ready(Ok(item));
        }
        let Some(selection) = self.external.as_ref() else {
            return Task::ready(Ok(None));
        };
        selection.read_async(&self.connection, foreground, background, &self.read_limit)
    }

    pub fn read_primary(&mut self) -> Option<ClipboardItem> {
        let offer = self.current_primary_offer.as_ref()?;
        if let Some(cached) = self.cached_primary_read.clone() {
            return Some(cached);
        }

        if offer.has_mime_type(&self.self_mime) {
            return self.primary_contents.as_deref().cloned();
        }

        let item = offer
            .read_text(&self.connection)
            .or_else(|| offer.read_image(&self.connection))?;

        self.cached_primary_read = Some(item.clone());
        Some(item)
    }

    pub fn send_bytes(&self, fd: OwnedFd, bytes: Vec<u8>) {
        self.send_payload(fd, TransferPayload::Bytes(bytes));
    }

    fn send_payload(&self, fd: OwnedFd, payload: TransferPayload) {
        if let Err(error) = enqueue_transfer(&self.loop_handle, fd, payload) {
            log::error!("error preparing Wayland data transfer: {error}");
        }
    }
}

enum TransferPayload {
    Bytes(Vec<u8>),
    SingleText(Rc<ClipboardItem>),
}

impl TransferPayload {
    fn text(item: &Rc<ClipboardItem>) -> Option<Self> {
        if let [ClipboardEntry::String(entry)] = item.entries()
            && !entry.text.is_empty()
        {
            return Some(Self::SingleText(item.clone()));
        }
        item.text().map(|text| Self::Bytes(text.into_bytes()))
    }

    fn bytes(&self) -> &[u8] {
        match self {
            Self::Bytes(bytes) => bytes,
            Self::SingleText(item) => {
                let [ClipboardEntry::String(entry)] = item.entries() else {
                    unreachable!("single text transfer holds one immutable string");
                };
                entry.text.as_bytes()
            }
        }
    }
}

fn enqueue_transfer<Data>(
    event_loop: &LoopHandle<'_, Data>,
    descriptor: OwnedFd,
    payload: TransferPayload,
) -> io::Result<()> {
    let fd = descriptor.as_raw_fd();
    // SAFETY: descriptor owns the valid fd for both calls.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags == -1 || libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) == -1 {
            return Err(io::Error::last_os_error());
        }
    }

    // Even a fast reader should yield between chunks so input can be dispatched.
    const WRITE_BUDGET: usize = 64 * 1024;
    let mut sent = 0;
    event_loop
        .insert_source(
            Generic::new(File::from(descriptor), Interest::WRITE, Mode::Level),
            move |_, file, _| {
                let mut file = &**file;
                let bytes = payload.bytes();
                let end = (sent + WRITE_BUDGET).min(bytes.len());
                match file.write(&bytes[sent..end]) {
                    Ok(0) => Ok(PostAction::Remove),
                    Ok(count) => {
                        sent += count;
                        if sent == bytes.len() {
                            Ok(PostAction::Remove)
                        } else {
                            Ok(PostAction::Continue)
                        }
                    }
                    Err(error)
                        if matches!(
                            error.kind(),
                            ErrorKind::WouldBlock | ErrorKind::Interrupted
                        ) =>
                    {
                        Ok(PostAction::Continue)
                    }
                    Err(_) => Ok(PostAction::Remove),
                }
            },
        )
        .map(|_| ())
        .map_err(|error| io::Error::other(error.error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calloop::{EventLoop, channel};
    use std::{
        io::Read,
        os::unix::net::UnixStream,
        thread,
        time::{Duration, Instant},
    };

    #[test]
    fn input_dispatches_before_the_clipboard_reader_resumes() {
        let (mut reader, writer) = UnixStream::pair().unwrap();
        let text = "á 🌙 clipboard history\n".repeat(140_000);
        let (sender, input) = channel::channel::<()>();
        let (resume, wait_for_input) = std::sync::mpsc::channel();
        let reader_thread = thread::spawn(move || {
            let responsive = wait_for_input.recv_timeout(Duration::from_secs(2)).is_ok();
            let mut received = Vec::new();
            reader.read_to_end(&mut received).unwrap();
            (responsive, received)
        });

        let mut events = EventLoop::try_new().unwrap();
        let handle = events.handle();
        handle
            .insert_source(input, move |event, _, _: &mut ()| {
                if matches!(event, channel::Event::Msg(())) {
                    let _ = resume.send(());
                }
            })
            .unwrap();
        let item = Rc::new(ClipboardItem::new_string(text.clone()));
        let payload = TransferPayload::text(&item).unwrap();
        enqueue_transfer(&handle, writer.into(), payload).unwrap();
        // A newer clipboard owner can replace its item while this receiver waits.
        drop(item);

        // Fill the unread socket before sending the independent input event.
        for _ in 0..16 {
            events.dispatch(Duration::ZERO, &mut ()).unwrap();
        }
        sender.send(()).unwrap();

        let until = Instant::now() + Duration::from_secs(5);
        while !reader_thread.is_finished() && Instant::now() < until {
            events.dispatch(Duration::from_millis(5), &mut ()).unwrap();
        }
        drop(events);
        let (responsive, received) = reader_thread.join().unwrap();
        assert!(responsive);
        assert!(received == text.as_bytes());
    }

    #[test]
    fn outgoing_text_matches_clipboard_projection() {
        let item = Rc::new(ClipboardItem {
            entries: vec!["中文".to_owned().into(), " a\u{301}".to_owned().into()],
        });
        let payload = TransferPayload::text(&item).unwrap();
        assert_eq!(payload.bytes(), item.text().unwrap().as_bytes());
        assert!(
            TransferPayload::text(&Rc::new(ClipboardItem::new_string(String::new()))).is_none()
        );
    }
}
