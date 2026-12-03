//! Output-only session recording presentation state.
use crate::terminal::{Terminal, TerminalEvent};
use gpui_kit::{Context, Subscription};
use nocterm_session::recording::RecordingOptions;
use nocterm_store::{AppendHandle, AppendMetadataChanged, RecordingRegistry};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordingStatus {
    path: Option<PathBuf>,
    error: Option<String>,
    finished: bool,
    bytes: u64,
}

impl RecordingStatus {
    pub fn path(&self) -> Option<PathBuf> {
        self.path.clone()
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub fn finished(&self) -> bool {
        self.finished
    }
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
}

#[derive(Default)]
pub(crate) struct OutputRecording {
    options: nocterm_session::LoggingOptions,
    registry: Option<Arc<RecordingRegistry>>,
    current: Option<(AppendHandle, Subscription)>,
    last_status: RecordingStatus,
}

impl OutputRecording {
    pub(crate) fn set_registry(&mut self, registry: Arc<RecordingRegistry>) {
        self.registry = Some(registry);
    }

    pub(crate) fn set_options(&mut self, options: nocterm_session::LoggingOptions) {
        self.options = options;
    }

    pub(crate) fn options(&self) -> &nocterm_session::LoggingOptions {
        &self.options
    }

    pub(crate) fn is_active(&self) -> bool {
        self.current.is_some()
    }

    pub(crate) fn status(&self) -> Option<RecordingStatus> {
        let last = &self.last_status;
        if let Some((current, _subscription)) = &self.current {
            let s = current.status();
            Some(RecordingStatus {
                path: s.path().cloned().or_else(|| last.path.clone()),
                error: s
                    .error()
                    .map(|e| e.to_string())
                    .or_else(|| last.error.clone()),
                finished: s.finished(),
                bytes: s.bytes().max(last.bytes),
            })
        } else if last.path.is_some() || last.bytes > 0 || last.finished {
            Some(last.clone())
        } else {
            None
        }
    }

    pub(crate) fn start(
        &mut self,
        cx: &mut Context<Terminal>,
    ) -> Result<(), nocterm_session::recording::RecordingError> {
        if self.is_active() {
            return Ok(());
        }
        let Some(registry) = &self.registry else {
            return Err(nocterm_session::recording::RecordingError::Unavailable);
        };

        let rec_options = RecordingOptions {
            directory: self.options.directory.clone(),
            max_file_mib: self.options.max_file_mib,
        };

        let handle = registry.open(rec_options, cx);
        let subscription = cx.subscribe(&handle.entity(), |_, _, _: &AppendMetadataChanged, cx| {
            cx.emit(TerminalEvent::RecordingChanged);
        });
        self.current = Some((handle, subscription));
        cx.notify();
        Ok(())
    }

    pub(crate) fn output(&mut self, bytes: &[u8], cx: &mut Context<Terminal>) {
        if let Some((current, _subscription)) = &self.current {
            current.output(bytes, cx);
        }
    }

    pub(crate) fn stop(&mut self, cx: &mut Context<Terminal>) {
        if let Some((current, subscription)) = self.current.take() {
            drop(subscription);
            current.stop(cx);
            let s = current.status();
            self.last_status = RecordingStatus {
                path: s.path().cloned(),
                error: s.error().map(|e| e.to_string()),
                finished: true,
                bytes: s.bytes(),
            };
            cx.notify();
        }
    }
}
