//! Terminal emulation: turns a byte stream into a grid, and input into bytes.
//!
//! Owns: screen emulation, selection, bounded text/search, negotiated input encoding,
//! incremental charset conversion and bounded shell-protocol observations.
//! Does not own: PTYs, transport I/O, window rendering or application scheduling.
//! Ports provided: graphics::GraphicDecoder for the native decoder. Settings section: none. Globals: none.
//! Invariants: input follows the negotiated terminal modes; snapshots expose this
//! crate's types; searches report typed limits instead of truncating silently,
//! and cancellation never publishes matches from an older generation. `Emulator::reset`
//! clears the screen in place and keeps the generation counting forward. Shell markers
//! describe observed output and never grant session or command-input authority.
//!
//! This crate is the only place that knows the emulation library
//! (`alacritty_terminal`). Everything it exposes is expressed in its own
//! types, so the renderer and the session code do not change if the engine
//! underneath does.
//!
//! * [`Emulator`] holds the screen: feed it output, read a [`Frame`].
//! * [`Emulator::text`] delegates bounded history/screen reads to a borrowed text reader.
//! * [`encode_key`], [`encode_mouse`], [`encode_paste`] and [`encode_focus`]
//!   produce what to send for user input, given the [`Modes`] the running
//!   program has set.

mod emulator;
pub mod graphics;
mod keys;
mod mouse;
mod osc_guard;
mod paste;
mod search;
mod shell_integration;
mod text;
mod text_codec;

pub use search::{
    CompletedSearch, MAX_NAVIGATION_MATCHES, MAX_REGEX_LINE_BYTES, MAX_SEARCH_QUERY, RegexWork,
    SearchAnchor, SearchBatch, SearchDirection, SearchError, SearchMatch, SearchNavigation,
    SearchOptions, SearchPoint, SearchProgress, SearchResult, SearchScan,
};

pub use emulator::{
    Cell, CellPoint, Color, Cursor, CursorShape, Effect, Emulator, EmulatorOptions, Frame,
    LineMetadata, Modes, Palette, Rgb, Scroll, SelectionKind, Side, Style, TermSize,
};
pub use keys::{
    KeyEncoding, KeyEvent, KeyEventKind, KeyPress, KeyboardState, Modifiers, ModifyOtherKeys,
    encode_key, encode_key_event, encode_text_commit,
};
pub use mouse::{MouseButton, MouseEvent, MouseEventKind, encode_mouse};
pub use paste::{encode_focus, encode_paste};
pub use text::{TextQuery, TextTail};

pub use shell_integration::{ShellInput, ShellIntegration};
pub use text_codec::TextCodec;
