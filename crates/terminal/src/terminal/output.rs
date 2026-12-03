//! Decode and advance session output, publishing semantic mode transitions.
use super::{Terminal, TerminalEvent};
use gpui_kit::Context;

pub(super) struct OutputState {
    paint: u64,
    search: u64,
    modes: nocterm_vt::Modes,
    input_error: bool,
}

impl Terminal {
    pub(super) fn apply_session_batch(
        &mut self,
        epoch: u64,
        batch: Vec<nocterm_session::Event>,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.lifecycle.is_current(epoch) {
            return false;
        }
        for event in batch {
            self.handle_event(event, cx);
        }
        true
    }

    pub(super) fn advance_output(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        let bytes = self.input.decode(bytes, false);
        self.recording.output(&bytes, cx);
        if self.input.advance_integration(&bytes) {
            cx.emit(TerminalEvent::Changed);
        }
        let before = self.output_state();
        let effects = self.screen.advance(&bytes);
        self.publish_output(before, effects, cx);
        self.schedule_sync(cx);
    }
    /// Paints the screen the host holds. The bytes are a picture, not output of
    /// the program: they are not recorded, and the decoder starts afresh so a
    /// character cut off before the reattach cannot corrupt the picture.
    pub(super) fn restore_screen(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        let charset = self.lifecycle.spec().options.charset.unwrap_or(
            self.deps
                .settings()
                .setting::<nocterm_ui::TerminalSettings>(cx)
                .charset,
        );
        // A decoder that has finished cannot be used again, so a picture is
        // decoded as a stream and the decoder is dropped afterwards: a cut-off
        // character at its end must not join the next output.
        self.input.reset_charset(charset);
        let bytes = self.input.decode(bytes, false);
        self.input.reset_charset(charset);
        self.input.forget_shell_state();
        let effects = self.screen.restore(&bytes);
        self.apply(effects, cx);
        self.schedule_sync(cx);
        self.refresh_find(cx);
        self.emit_output(cx);
        cx.emit(TerminalEvent::Changed);
    }
    pub(crate) fn display_revision(&self) -> u64 {
        self.screen.revision()
    }
    pub(super) fn emit_output(&mut self, cx: &mut Context<Self>) {
        self.screen.emit_output(cx);
    }
    pub fn scroll(&mut self, scroll: nocterm_vt::Scroll, cx: &mut Context<Self>) {
        self.screen.scroll(scroll, cx);
    }
    pub(crate) fn prepare_input(&mut self, cx: &mut Context<Self>) {
        self.screen.prepare_input(cx);
    }
    pub(crate) fn complete_native_paste(&mut self, cx: &mut Context<Self>) {
        self.screen.complete_native_paste(cx);
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.screen.select_all(cx);
    }
    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.screen.clear_selection(cx);
    }
    pub fn begin_selection(
        &mut self,
        kind: nocterm_vt::SelectionKind,
        at: nocterm_vt::CellPoint,
        side: nocterm_vt::Side,
        cx: &mut Context<Self>,
    ) {
        self.screen.begin_selection(kind, at, side, cx);
    }
    pub fn extend_selection(
        &mut self,
        at: nocterm_vt::CellPoint,
        side: nocterm_vt::Side,
        scroll: i32,
        cx: &mut Context<Self>,
    ) -> bool {
        self.screen.extend_selection(at, side, scroll, cx)
    }
    pub fn find(&self) -> &super::FindState {
        self.screen.find()
    }
    pub fn begin_find(
        &mut self,
        query: String,
        direction: nocterm_vt::SearchDirection,
        anchor: Option<nocterm_vt::SearchPoint>,
        cx: &mut Context<Self>,
    ) {
        self.screen.begin_find(query, direction, anchor, cx);
    }
    pub fn set_find_options(&mut self, options: nocterm_vt::SearchOptions, cx: &mut Context<Self>) {
        self.screen.set_find_options(options, cx);
    }
    pub fn find_next(&mut self, previous: bool, cx: &mut Context<Self>) {
        self.screen.find_next(previous, cx);
    }
    pub fn clear_find(&mut self, cx: &mut Context<Self>) {
        self.screen.clear_find(cx);
    }
    pub(super) fn refresh_find(&mut self, cx: &mut Context<Self>) {
        self.screen.refresh_find(cx);
    }

    pub(super) fn output_state(&self) -> OutputState {
        let emulator = self.emulator();
        OutputState {
            paint: emulator.paint_generation(),
            search: emulator.search_generation(),
            modes: emulator.modes(),
            input_error: self.input.has_input_error(),
        }
    }

    pub(super) fn publish_output(
        &mut self,
        before: OutputState,
        effects: Vec<nocterm_vt::Effect>,
        cx: &mut Context<Self>,
    ) {
        self.apply(effects, cx);
        let after = self.output_state();
        if before.modes.alt_screen != after.modes.alt_screen {
            // Panels cache command availability across full-screen transitions.
            cx.emit(TerminalEvent::Changed);
        }
        let revision = self.display_revision();
        if before.search != after.search {
            self.refresh_find(cx);
        }
        if before.paint != after.paint {
            if revision == self.display_revision() {
                self.emit_output(cx);
            }
        } else if before.modes != after.modes || before.input_error != after.input_error {
            cx.emit(TerminalEvent::InputChanged);
        }
    }
}
