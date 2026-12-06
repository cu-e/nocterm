//! Status text and its error emphasis have one presentation owner.
enum ResponseWait {
    First { _task: gpui::Task<()> },
    Delayed,
}
pub(super) struct ThreadNotice {
    text: String,
    error: bool,
    waiting: Option<ResponseWait>,
}
impl Default for ThreadNotice {
    fn default() -> Self {
        Self {
            text: "Ready — send a message to start the agent".into(),
            error: false,
            waiting: None,
        }
    }
}
impl ThreadNotice {
    pub(super) fn text(&self) -> String {
        self.text.clone()
    }
    pub(super) fn is_error(&self) -> bool {
        self.error
    }
    /// A text-only transition deliberately retains existing error emphasis.
    pub(super) fn present(&mut self, text: String) {
        self.waiting = None;
        self.text = text;
    }
    pub(super) fn clear_text(&mut self) {
        self.waiting = None;
        self.text.clear();
    }
    pub(super) fn wait_for_response(&mut self, task: gpui::Task<()>) {
        self.present("Waiting for agent…".into());
        self.waiting = Some(ResponseWait::First { _task: task });
    }
    pub(super) fn response_delayed(&mut self) -> bool {
        if !matches!(self.waiting, Some(ResponseWait::First { .. })) {
            return false;
        }
        self.waiting = Some(ResponseWait::Delayed);
        self.text = "Still waiting… Stop to retry".into();
        true
    }
    pub(super) fn waiting_too_long(&self) -> bool {
        matches!(self.waiting, Some(ResponseWait::Delayed))
    }
    pub(super) fn received_response(&mut self) {
        if self.waiting.is_some() {
            self.present("Thinking…".into());
        }
    }
    pub(super) fn mark_error(&mut self) {
        self.error = true;
    }
    pub(super) fn clear_error(&mut self) {
        self.error = false;
    }
}
