/*
 * Copyright 2022 - 2025 Zed Industries, Inc.
 * License: Apache-2.0
 * See LICENSE-APACHE for complete license terms
 *
 * Adapted from the x11 submodule of the arboard project https://github.com/1Password/arboard
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 *
 * Copyright 2022 The Arboard contributors
 *
 * The project to which this file belongs is licensed under either of
 * the Apache 2.0 or the MIT license at the licensee's choice. The terms
 * and conditions of the chosen license apply to this file.
*/

//! External selection conversion over a private X11 connection.

use std::{
    os::fd::AsRawFd,
    time::{Duration, Instant},
};

use filedescriptor::{FileDescriptor, Pipe};
use gpui::{ClipboardItem, ClipboardReadError, ForegroundExecutor, Image, ImageFormat, Task, hash};
use smol::lock::Semaphore;
use std::sync::Arc;
use strum::IntoEnumIterator;
use x11rb::{
    NONE,
    connection::Connection as _,
    protocol::{
        Event,
        xproto::{
            Atom, AtomEnum, ConnectionExt as _, Property, PropertyNotifyEvent,
            SelectionNotifyEvent, Time, Window,
        },
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use super::{
    ClipboardData, Error, Result, into_unknown,
    protocol::{Atoms, XContext},
};

// Some clipboard items, like images, may take a very long time to produce a
// `SelectionNotify`. Multiple seconds long.
const LONG_TIMEOUT_DUR: Duration = Duration::from_millis(4000);
const SHORT_TIMEOUT_DUR: Duration = Duration::from_millis(10);

enum ReadSelNotifyResult {
    GotData(ClipboardData),
    IncrStarted,
    EventNotRecognized,
}

pub(super) struct SelectionReader<'a> {
    context: XContext,
    atoms: &'a Atoms,
    selection: Atom,
    limits: Option<ReadLimits<'a>>,
}

impl<'a> SelectionReader<'a> {
    pub(super) fn new(atoms: &'a Atoms, selection: Atom) -> Result<Self> {
        Ok(Self {
            context: XContext::new()?,
            atoms,
            selection,
            limits: None,
        })
    }

    fn property_words(&self) -> u32 {
        self.limits
            .map_or(u32::MAX / 4, |_| MAX_READ_BYTES as u32 / 4)
    }

    fn check_property(&self, bytes_after: u32, length: usize, accumulated: usize) -> Result<()> {
        if self.limits.is_some() && (bytes_after != 0 || length > MAX_READ_BYTES - accumulated) {
            return Err(Error::ReadTooLarge);
        }
        Ok(())
    }

    pub(super) fn read(&self, formats: &[Atom]) -> Result<ClipboardData> {
        let highest_precedence_format = match self.read_single(self.atoms.TARGETS) {
            Err(err @ (Error::ReadStopped | Error::ReadTooLarge)) => return Err(err),
            Err(err) => {
                log::trace!("Clipboard TARGETS query failed with {err:?}");
                None
            }
            Ok(ClipboardData { bytes, format }) => {
                if format == self.atoms.ATOM {
                    let available_formats = Self::parse_formats(&bytes);
                    formats
                        .iter()
                        .find(|format| available_formats.contains(format))
                } else {
                    log::trace!(
                        "Unexpected clipboard TARGETS format {}",
                        self.context.atom_name(format)
                    );
                    None
                }
            }
        };

        if let Some(&format) = highest_precedence_format {
            let data = self.read_single(format)?;
            if !formats.contains(&data.format) {
                // This shouldn't happen since the format is from the TARGETS list.
                log::trace!(
                    "Conversion to {} responded with {} which is not supported",
                    self.context.atom_name(format),
                    self.context.atom_name(data.format),
                );
                return Err(Error::ConversionFailure);
            }
            return Ok(data);
        }

        log::trace!("Falling back on attempting to convert clipboard to each format.");
        for format in formats {
            match self.read_single(*format) {
                Ok(data) => {
                    if formats.contains(&data.format) {
                        return Ok(data);
                    } else {
                        log::trace!(
                            "Conversion to {} responded with {} which is not supported",
                            self.context.atom_name(*format),
                            self.context.atom_name(data.format),
                        );
                        continue;
                    }
                }
                Err(Error::ContentNotAvailable) => {
                    continue;
                }
                Err(e) => {
                    log::trace!(
                        "Conversion to {} failed: {}",
                        self.context.atom_name(*format),
                        e
                    );
                    return Err(e);
                }
            }
        }
        log::trace!("All conversions to supported formats failed.");
        Err(Error::ContentNotAvailable)
    }

    fn parse_formats(bytes: &[u8]) -> Vec<Atom> {
        bytes
            .chunks_exact(4)
            .map(|chunk| u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
            .collect()
    }

    fn read_single(&self, target_format: Atom) -> Result<ClipboardData> {
        if let Some(limits) = self.limits {
            limits.check()?;
        }
        let reader = &self.context;
        // Delete the property so that we can detect (using property notify)
        // when the selection owner receives our request.
        reader
            .conn
            .delete_property(reader.win_id, self.atoms.ARBOARD_CLIPBOARD)
            .map_err(into_unknown)?;

        // request to convert the clipboard selection to our data type(s)
        reader
            .conn
            .convert_selection(
                reader.win_id,
                self.selection,
                target_format,
                self.atoms.ARBOARD_CLIPBOARD,
                Time::CURRENT_TIME,
            )
            .map_err(into_unknown)?;
        reader.conn.sync().map_err(into_unknown)?;

        log::trace!("Finished `convert_selection`");

        let mut incr_data: Vec<u8> = Vec::new();
        let mut using_incr = false;

        let mut timeout_end = Instant::now() + LONG_TIMEOUT_DUR;

        while let Some(event) = next_event(&reader.conn, timeout_end, self.limits)? {
            match event {
                // The first response after requesting a selection.
                Event::SelectionNotify(event) => {
                    log::trace!("Read SelectionNotify");
                    let result = self.handle_read_selection_notify(
                        target_format,
                        &mut using_incr,
                        &mut incr_data,
                        event,
                    )?;
                    match result {
                        ReadSelNotifyResult::GotData(data) => return Ok(data),
                        ReadSelNotifyResult::IncrStarted => {
                            // This means we received an indication that an the
                            // data is going to be sent INCRementally. Let's
                            // reset our timeout.
                            timeout_end += SHORT_TIMEOUT_DUR;
                        }
                        ReadSelNotifyResult::EventNotRecognized => (),
                    }
                }
                // If the previous SelectionNotify event specified that the data
                // will be sent in INCR segments, each segment is transferred in
                // a PropertyNotify event.
                Event::PropertyNotify(event) => {
                    let result = self.handle_read_property_notify(
                        target_format,
                        using_incr,
                        &mut incr_data,
                        &mut timeout_end,
                        event,
                    )?;
                    if result {
                        return Ok(ClipboardData {
                            bytes: incr_data,
                            format: target_format,
                        });
                    }
                }
                _ => log::trace!(
                    "An unexpected event arrived while reading the clipboard: {:?}",
                    event
                ),
            }
        }
        log::info!("Time-out hit while reading the clipboard.");
        Err(Error::ContentNotAvailable)
    }

    fn handle_read_selection_notify(
        &self,
        target_format: u32,
        using_incr: &mut bool,
        incr_data: &mut Vec<u8>,
        event: SelectionNotifyEvent,
    ) -> Result<ReadSelNotifyResult> {
        // The property being set to NONE means that the `convert_selection`
        // failed.

        // According to: https://tronche.com/gui/x/icccm/sec-2.html#s-2.4
        // the target must be set to the same as what we requested.
        if event.property == NONE || event.target != target_format {
            return Err(Error::ContentNotAvailable);
        }
        if self.atoms.kind_of(event.selection).is_none() {
            log::info!(
                "Received a SelectionNotify for a selection other than CLIPBOARD, PRIMARY or SECONDARY. This is unexpected."
            );
            return Ok(ReadSelNotifyResult::EventNotRecognized);
        }
        if *using_incr {
            log::warn!("Received a SelectionNotify while already expecting INCR segments.");
            return Ok(ReadSelNotifyResult::EventNotRecognized);
        }
        // Accept any property type. The property type will typically match the format type except
        // when it is `TARGETS` in which case it is `ATOM`. `ANY` is provided to handle the case
        // where the clipboard is not convertible to the requested format. In this case
        // `reply.type_` will have format information, but `bytes` will only be non-empty if `ANY`
        // is provided.
        let property_type = AtomEnum::ANY;
        // request the selection
        let mut reply = self
            .context
            .conn
            .get_property(
                true,
                event.requestor,
                event.property,
                property_type,
                0,
                self.property_words(),
            )
            .map_err(into_unknown)?
            .reply()
            .map_err(into_unknown)?;

        self.check_property(reply.bytes_after, reply.value.len(), 0)?;

        // we found something
        if reply.type_ == self.atoms.INCR {
            // Note that we call the get_property again because we are
            // indicating that we are ready to receive the data by deleting the
            // property, however deleting only works if the type matches the
            // property type. But the type didn't match in the previous call.
            reply = self
                .context
                .conn
                .get_property(
                    true,
                    event.requestor,
                    event.property,
                    self.atoms.INCR,
                    0,
                    self.property_words(),
                )
                .map_err(into_unknown)?
                .reply()
                .map_err(into_unknown)?;
            log::trace!("Receiving INCR segments");
            *using_incr = true;
            if self.limits.is_none() && reply.value_len == 4 {
                let min_data_len = reply
                    .value32()
                    .and_then(|mut vals| vals.next())
                    .unwrap_or(0);
                incr_data.reserve(min_data_len as usize);
            }
            Ok(ReadSelNotifyResult::IncrStarted)
        } else {
            Ok(ReadSelNotifyResult::GotData(ClipboardData {
                bytes: reply.value,
                format: reply.type_,
            }))
        }
    }

    /// Returns Ok(true) when the incr_data is ready
    fn handle_read_property_notify(
        &self,
        target_format: u32,
        using_incr: bool,
        incr_data: &mut Vec<u8>,
        timeout_end: &mut Instant,
        event: PropertyNotifyEvent,
    ) -> Result<bool> {
        if event.atom != self.atoms.ARBOARD_CLIPBOARD || event.state != Property::NEW_VALUE {
            return Ok(false);
        }
        if !using_incr {
            // This must mean the selection owner received our request, and is
            // now preparing the data
            return Ok(false);
        }
        let reply = self
            .context
            .conn
            .get_property(
                true,
                event.window,
                event.atom,
                if target_format == self.atoms.TARGETS {
                    self.atoms.ATOM
                } else {
                    target_format
                },
                0,
                self.property_words(),
            )
            .map_err(into_unknown)?
            .reply()
            .map_err(into_unknown)?;

        self.check_property(reply.bytes_after, reply.value.len(), incr_data.len())?;

        // log::trace!("Received segment. value_len {}", reply.value_len,);
        if reply.value_len == 0 {
            // This indicates that all the data has been sent.
            return Ok(true);
        }
        if self.limits.is_some() {
            let next_len = incr_data.len() + reply.value.len();
            if next_len > incr_data.capacity() {
                let capacity = (incr_data.capacity() * 2).max(next_len).min(MAX_READ_BYTES);
                incr_data.reserve_exact(capacity - incr_data.len());
            }
        }
        incr_data.extend(reply.value);

        // Let's reset our timeout, since we received a valid chunk.
        *timeout_end = Instant::now() + SHORT_TIMEOUT_DUR;

        // Not yet complete
        Ok(false)
    }
}

const MAX_READ_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy)]
struct ReadLimits<'a> {
    cancel: &'a FileDescriptor,
    deadline: Instant,
}

impl ReadLimits<'_> {
    fn check(self) -> Result<()> {
        if Instant::now() >= self.deadline {
            return Err(Error::ReadStopped);
        }
        let mut poll = [poll_input(self.cancel.as_raw_fd())];
        match filedescriptor::poll(&mut poll, Some(Duration::ZERO)) {
            Ok(0) => Ok(()),
            Ok(_) => Err(Error::ReadStopped),
            Err(filedescriptor::Error::Poll(error))
                if error.kind() == std::io::ErrorKind::Interrupted =>
            {
                Ok(())
            }
            Err(error) => Err(into_unknown(error)),
        }
    }
}

pub(super) fn read_async(
    foreground: &ForegroundExecutor,
    atoms: Atoms,
    owner: Window,
    limit: &Arc<Semaphore>,
) -> Task<Result<Option<ClipboardItem>, ClipboardReadError>> {
    let Some(permit) = limit.try_acquire_arc() else {
        return Task::ready(Err(ClipboardReadError::Unavailable));
    };
    let Ok(Pipe {
        read: cancel,
        write: cancel_on_drop,
    }) = Pipe::new()
    else {
        return Task::ready(Err(ClipboardReadError::Unavailable));
    };
    let deadline = Instant::now() + LONG_TIMEOUT_DUR;
    foreground.spawn(async move {
        let result = smol::unblock(move || {
            let _permit = permit;
            let limits = ReadLimits {
                cancel: &cancel,
                deadline,
            };
            limits.check()?;
            let mut reader = SelectionReader::new(&atoms, atoms.CLIPBOARD)?;
            reader.limits = Some(limits);
            if reader.context.selection_owner(atoms.CLIPBOARD)? != owner {
                return Err(Error::ReadStopped);
            }
            let item = read_item(&atoms, |formats| reader.read(formats))?;
            if reader.context.selection_owner(atoms.CLIPBOARD)? != owner {
                return Err(Error::ReadStopped);
            }
            Ok(item)
        })
        .await;
        drop(cancel_on_drop);
        match result {
            Ok(item) => Ok(Some(item)),
            Err(Error::ContentNotAvailable) => Ok(None),
            Err(Error::ConversionFailure | Error::ReadTooLarge) => {
                Err(ClipboardReadError::UnsupportedContent)
            }
            Err(error) => {
                log::debug!("X11 clipboard read failed: {error}");
                Err(ClipboardReadError::Unavailable)
            }
        }
    })
}

fn next_event(
    conn: &RustConnection,
    deadline: Instant,
    limits: Option<ReadLimits<'_>>,
) -> Result<Option<Event>> {
    let effective_deadline = limits.map_or(deadline, |limits| limits.deadline.min(deadline));
    loop {
        if Instant::now() >= effective_deadline {
            break;
        }
        // x11rb may already have decoded events even when the socket has no bytes.
        if let Some(event) = conn.poll_for_event().map_err(into_unknown)? {
            return Ok(Some(event));
        }
        if !wait_readable(
            conn.stream(),
            effective_deadline,
            limits.map(|limits| limits.cancel),
        )? {
            break;
        }
    }
    if let Some(limits) = limits {
        limits.check()?;
    }
    Ok(None)
}

fn poll_input(fd: std::os::fd::RawFd) -> filedescriptor::pollfd {
    filedescriptor::pollfd {
        fd,
        events: filedescriptor::POLLIN,
        revents: 0,
    }
}

fn wait_readable(
    fd: &impl AsRawFd,
    deadline: Instant,
    cancel: Option<&FileDescriptor>,
) -> Result<bool> {
    let mut poll = [
        poll_input(fd.as_raw_fd()),
        poll_input(cancel.map_or(-1, AsRawFd::as_raw_fd)),
    ];
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(false);
        }
        // filedescriptor truncates to whole milliseconds. Round up to avoid
        // repeated zero-time polls at the end of an incremental chunk's deadline.
        let wait = Duration::from_millis(remaining.as_nanos().div_ceil(1_000_000) as u64);
        match filedescriptor::poll(&mut poll, Some(wait)) {
            Ok(0) => return Ok(false),
            Ok(_) if poll[1].revents != 0 => return Err(Error::ReadStopped),
            Ok(_) if poll[0].revents & libc::POLLNVAL != 0 => {
                return Err(into_unknown(std::io::Error::from_raw_os_error(libc::EBADF)));
            }
            // On HUP or ERR let x11rb drain and report the connection error.
            Ok(_) => return Ok(true),
            Err(filedescriptor::Error::Poll(error))
                if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(into_unknown(error)),
        }
    }
}

pub(super) fn read_item(
    atoms: &Atoms,
    read: impl FnOnce(&[Atom]) -> Result<ClipboardData>,
) -> Result<ClipboardItem> {
    let image_entries = ImageFormat::iter()
        .map(|format| (atoms.image_format_atom(format), format))
        .collect::<Vec<_>>();

    let text_format_atoms: &[Atom] = &[
        atoms.UTF8_STRING,
        atoms.UTF8_MIME_0,
        atoms.UTF8_MIME_1,
        atoms.STRING,
        atoms.TEXT,
        atoms.TEXT_MIME_UNKNOWN,
    ];

    // image formats first, as they are more specific, and read will return the first
    // format that the contents can be converted to
    let mut format_atoms = Vec::with_capacity(image_entries.len() + text_format_atoms.len());
    format_atoms.extend(image_entries.iter().map(|(atom, _)| *atom));
    format_atoms.extend_from_slice(text_format_atoms);

    let result = read(&format_atoms)?;

    for (format_atom, image_format) in image_entries {
        if result.format == format_atom {
            let bytes = result.bytes;
            let id = hash(&bytes);
            return Ok(ClipboardItem::new_image(&Image {
                id,
                format: image_format,
                bytes,
            }));
        }
    }

    let text = if result.format == atoms.STRING {
        // ISO Latin-1
        // See: https://stackoverflow.com/questions/28169745/what-are-the-options-to-convert-iso-8859-1-latin-1-to-a-string-utf-8
        result.bytes.into_iter().map(|c| c as char).collect()
    } else {
        String::from_utf8(result.bytes).map_err(|_| Error::ConversionFailure)?
    };
    Ok(ClipboardItem::new_string(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write as _, os::unix::net::UnixStream, thread};

    #[test]
    fn readable_x11_socket_wakes_the_selection_wait() {
        let (socket, mut owner) = UnixStream::pair().unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        let sender = thread::spawn(move || owner.write_all(b"X").unwrap());
        assert!(wait_readable(&socket, deadline, None).unwrap());
        sender.join().unwrap();
    }

    #[test]
    fn dropping_the_request_interrupts_a_waiting_selection() {
        let (socket, _owner) = UnixStream::pair().unwrap();
        let Pipe { read, write } = Pipe::new().unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        let worker = thread::spawn(move || wait_readable(&socket, deadline, Some(&read)));
        drop(write);
        assert!(matches!(worker.join().unwrap(), Err(Error::ReadStopped)));
    }

    #[test]
    fn an_idle_x11_socket_expires_at_the_selection_deadline() {
        let (socket, _owner) = UnixStream::pair().unwrap();
        let deadline = Instant::now() + Duration::from_millis(10);
        assert!(!wait_readable(&socket, deadline, None).unwrap());
        assert!(Instant::now() >= deadline);
    }
}
