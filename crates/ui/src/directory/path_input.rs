//! Explorer navigation, inline edits and form fields share one asynchronous completion lifecycle.
#[cfg(test)]
mod navigation_tests;
mod popup;
mod request;
mod state;
#[cfg(test)]
mod tests;

use gpui_kit::{
    AnyWindowHandle, App, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyBinding,
    ScrollStrategy, SharedString, Subscription, UniformListScrollHandle, Window,
    base::TestSupportExt as _,
    component::{
        ActiveTheme as _, Sizable as _,
        input::{self, Input, InputEvent, InputState, RopeExt as _},
        v_flex,
    },
    div,
    prelude::*,
};
use nocterm_explorer::directory::Directory;
use nocterm_explorer::directory::{
    Candidate, CompletionKind, Cycle, DirectoryError, DirectoryRead, Query, resolve,
};
use request::Request;
use state::{CompletionState, LocationState, NavigationState};
use std::sync::Arc;

const KEY_CONTEXT: &str = "DirectoryPathInput";

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum NavigationMode {
    #[default]
    CloseEditor,
    KeepEditing,
}
pub struct Navigate {
    pub directory: Directory,
    pub mode: NavigationMode,
}

// The display and native editor share actual pixel metrics, including border space.
fn path_metrics<T: Styled>(element: T) -> T {
    element
        .text_size(gpui_kit::px(12.))
        .line_height(gpui_kit::px(18.))
        .h(gpui_kit::px(28.))
        .px(gpui_kit::px(8.))
        .py(gpui_kit::px(4.))
}

type ConfigureInput = Box<dyn Fn(Input, &App) -> Input>;
enum Presentation {
    Explorer,
    Inline(&'static str, &'static str),
    Field(Option<ConfigureInput>),
}

pub struct PathInput {
    input: Entity<InputState>,
    presentation: Presentation,
    window: AnyWindowHandle,
    focus: FocusHandle,
    location: LocationState,
    navigation: NavigationState,
    completion: CompletionState,
    scroll: UniformListScrollHandle,
    _subscription: Subscription,
}
/// A native or completion edit invalidates validation in the parent form.
pub enum PathInputEvent {
    Changed,
}
impl EventEmitter<Navigate> for PathInput {}
impl EventEmitter<PathInputEvent> for PathInput {}
impl PathInput {
    pub fn new(
        reader: Arc<dyn DirectoryRead>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Directory path"));
        Self::with_input(input, Some(reader), window, cx)
    }

    /// Compact literal editor. The enclosing form handles Enter, Escape and blur.
    /// A missing source keeps editing available without guessing a filesystem.
    pub fn inline(
        id: &'static str,
        label: &'static str,
        directory: Directory,
        reader: Option<Arc<dyn DirectoryRead>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let value = directory.text().unwrap_or_default();
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx).default_value(value.to_owned());
            let end = input.text().offset_to_position(input.text().len());
            input.set_cursor_position(end, window, cx);
            input
        });
        let mut editor = Self::with_input(input, reader, window, cx);
        editor.presentation = Presentation::Inline(id, label);
        editor.navigation.edit(value);
        editor.location.accept(directory, None);
        editor
    }

    /// Reuse a form's input, focus and change subscriptions. Cycling candidates
    /// leaves the native text untouched until Enter or a pointer selection.
    pub fn field(
        input: Entity<InputState>,
        base: Option<Directory>,
        reader: Arc<dyn DirectoryRead>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut editor = Self::with_input(input, Some(reader), window, cx);
        editor.presentation = Presentation::Field(None);
        editor
            .navigation
            .edit(editor.input.read(cx).value().as_ref());
        if let Some(directory) = base {
            editor.location.accept(directory, None);
        }
        editor
    }

    pub fn configure_input(mut self, configure: impl Fn(Input, &App) -> Input + 'static) -> Self {
        if let Presentation::Field(style) = &mut self.presentation {
            *style = Some(Box::new(configure));
        }
        self
    }

    pub fn completion_kind(mut self, kind: CompletionKind) -> Self {
        self.completion.set_kind(kind);
        self
    }

    pub fn files(self) -> Self {
        self.completion_kind(CompletionKind::Paths)
    }

    /// Retain the native draft, discarding suggestions from the old source.
    pub fn set_source(
        &mut self,
        base: Option<Directory>,
        reader: Arc<dyn DirectoryRead>,
        cx: &mut Context<Self>,
    ) {
        self.invalidate(true);
        self.location.replace_reader(Some(reader));
        if let Some(directory) = base {
            self.location.accept(directory, None);
        }
        self.navigation.edit(self.input.read(cx).value().as_ref());
        cx.notify();
    }

    fn explorer(&self) -> bool {
        matches!(self.presentation, Presentation::Explorer)
    }

    fn field_mode(&self) -> bool {
        matches!(self.presentation, Presentation::Field(_))
    }

    fn with_input(
        input: Entity<InputState>,
        reader: Option<Arc<dyn DirectoryRead>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.subscribe(&input, |this, input, event, cx| match event {
            InputEvent::Change => {
                let value = input.read(cx).value();
                if !this.navigation.draft_changed(value.as_ref()) {
                    return;
                }
                this.invalidate(false);
                cx.emit(PathInputEvent::Changed);
                cx.notify();
            }
            InputEvent::Blur => {
                this.invalidate(false);
                if this.explorer() {
                    this.navigation.close_editor();
                }
                cx.notify();
            }
            _ => {}
        });
        Self {
            input,
            presentation: Presentation::Explorer,
            window: window.window_handle(),
            focus: cx.focus_handle(),
            location: LocationState::new(reader),
            navigation: NavigationState::default(),
            completion: CompletionState::default(),
            scroll: UniformListScrollHandle::default(),
            _subscription: subscription,
        }
    }

    pub fn replace_reader(
        &mut self,
        reader: Option<Arc<dyn DirectoryRead>>,
        cx: &mut Context<Self>,
    ) {
        self.invalidate(true);
        self.location.replace_reader(reader);
        self.navigation.reset();
        cx.notify();
    }

    pub fn navigating(&self) -> bool {
        self.navigation.navigating()
    }

    /// Called for every listing, including refresh and other navigation controls.
    pub fn begin_navigation_with_mode(&mut self, mode: NavigationMode, cx: &mut Context<Self>) {
        self.invalidate(true);
        self.navigation.begin(mode);
        cx.notify();
    }

    pub fn accept(
        &mut self,
        directory: Directory,
        home: Option<Directory>,
        cx: &mut Context<Self>,
    ) {
        self.invalidate(true);
        let value = match &directory {
            Directory::Local(path) => path.to_str().map(str::to_owned),
            Directory::Remote(path) => Some(path.clone()),
        };
        self.location.accept(directory, home);
        self.navigation.accepted(value.as_deref());
        let generation = self.completion.generation();
        let entity = cx.entity().downgrade();
        let handle = self.window;
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                let _ = entity.update(cx, |this, cx| {
                    if this.completion.generation() != generation {
                        return;
                    }
                    if this.navigation.editing()
                        && let Some(value) = value
                    {
                        this.input
                            .update(cx, |input, cx| input.replace_all(value, window, cx));
                    } else if this.input.read(cx).focus_handle(cx).is_focused(window) {
                        window.focus(&this.focus, cx);
                    }
                });
            });
        });
        cx.notify();
    }

    pub fn navigation_failed(&mut self, error: String, cx: &mut Context<Self>) {
        self.navigation.failed(error);
        cx.notify();
    }

    /// The literal draft currently shown to the user.
    pub fn draft(&self, cx: &App) -> String {
        if self.navigation.editing() {
            self.input.read(cx).value().to_string()
        } else {
            self.location
                .directory()
                .and_then(Directory::text)
                .unwrap_or_default()
                .to_owned()
        }
    }
    pub fn visible_error(&self) -> Option<String> {
        self.navigation.visible_error()
    }
    pub fn directory(&self) -> Option<&Directory> {
        self.location.directory()
    }
    /// Resolve a form's current literal draft using the captured accepted location.
    pub fn resolved(&self, cx: &App) -> Result<Directory, nocterm_explorer::directory::PathError> {
        let base = self
            .location
            .directory()
            .ok_or(nocterm_explorer::directory::PathError::HomeUnavailable)?;
        resolve(&self.draft(cx), base, self.location.home())
    }
    fn invalidate(&mut self, cache: bool) {
        self.completion.invalidate(cache);
    }

    fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(directory) = self.location.directory() else {
            return;
        };
        if self.navigation.navigating() {
            return;
        }
        let value = match directory {
            Directory::Local(path) => match path.to_str() {
                Some(path) => path.to_owned(),
                None => {
                    self.navigation.unrepresentable();
                    cx.notify();
                    return;
                }
            },
            Directory::Remote(path) => path.clone(),
        };
        self.invalidate(false);
        self.navigation.edit(&value);
        self.input.update(cx, |input, cx| {
            input.set_value(value, window, cx);
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.synchronize_draft(cx);
        if self.navigation.navigating() {
            return;
        }
        let Some(base) = self.location.directory() else {
            return;
        };
        match resolve(
            self.input.read(cx).value().as_ref(),
            base,
            self.location.home(),
        ) {
            Ok(directory) => {
                let mode = if self.popup_visible() {
                    NavigationMode::KeepEditing
                } else {
                    NavigationMode::CloseEditor
                };
                self.begin_navigation_with_mode(mode, cx);
                cx.emit(Navigate { directory, mode });
            }
            Err(error) => {
                self.navigation.report_error(error.to_string());
                cx.notify();
            }
        }
        let _ = window;
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.invalidate(false);
        self.navigation.close_editor();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Native Change may arrive after the next keyboard action in the same update.
    /// Invalidate stale suggestions before that action can replace or submit a draft.
    fn synchronize_draft(&mut self, cx: &mut Context<Self>) {
        let value = self.input.read(cx).value().to_string();
        if self.navigation.draft_changed(&value) {
            self.invalidate(false);
            cx.notify();
        }
    }

    fn completion_error(&mut self, error: DirectoryError, window: &mut Window, cx: &mut App) {
        if !self.explorer() {
            crate::notice::warning(
                window,
                cx,
                "directory-completion",
                "Could not suggest folders",
                error.to_string(),
            );
        } else {
            self.navigation.report_error(error.to_string());
        }
    }

    fn complete(&mut self, reverse: bool, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if self.navigation.navigating() {
            return;
        }
        self.synchronize_draft(cx);
        if (self.field_mode() && self.completion.cycle().is_some())
            || self.completion.continue_cycle()
        {
            self.advance(reverse, window, cx);
            return;
        }
        if self.completion.adjust_pending(reverse) {
            return;
        }
        let value = self.input.read(cx).value();
        let descend = !self.explorer() && self.completion.kind() == CompletionKind::Directories;
        let request = match Request::prepare(value.as_ref(), &self.location, descend) {
            Ok(Request::Ready(query)) => match self.completion.cached(query) {
                Ok(()) => return self.advance(reverse, window, cx),
                Err(query) => Request::Ready(query),
            },
            Ok(request) => request,
            Err(error) => {
                self.completion_error(error.into(), window, cx);
                cx.notify();
                return;
            }
        };
        self.navigation.clear_error();
        let reader = self.location.reader();
        let kind = self.completion.kind();
        let (generation, cancel) = self.completion.begin(reverse);
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(request.run(reader, cancel, kind))
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.completion.generation() != generation || !this.completion.loading() {
                    return;
                }
                match result {
                    Ok(result) => {
                        if let Some(home) = result.home {
                            this.location.remember_home(home);
                        }
                        if let Some(value) = this.completion.loaded(result.query, result.entries) {
                            this.preview(value, window, cx);
                        }
                    }
                    Err(error) => {
                        this.completion.failed();
                        this.completion_error(error, window, cx);
                    }
                }
                cx.notify();
            });
        });
        self.completion.own_task(task);
        cx.notify();
    }

    fn popup_visible(&self) -> bool {
        self.navigation.editing() && self.completion.visible()
    }

    fn arrow(&mut self, reverse: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.synchronize_draft(cx);
        if !self.popup_visible() || self.navigation.navigating() {
            cx.propagate();
            return;
        }
        cx.stop_propagation();
        if !self.completion.adjust_pending(reverse) {
            self.advance(reverse, window, cx);
        }
    }

    fn advance(&mut self, reverse: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(value) = self.completion.advance(reverse) {
            self.preview(value, window, cx);
        }
        cx.notify();
    }

    fn preview(&mut self, value: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.field_mode() {
            self.apply(value, window, cx);
        }
        if let Some(index) = self.completion.selected() {
            self.scroll.scroll_to_item(index, ScrollStrategy::Top);
        }
    }

    /// A parent capturing Enter before the input can accept a suggestion first.
    pub fn accept_suggestion(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.synchronize_draft(cx);
        if !self.popup_visible() {
            return false;
        }
        if let Some(index) = self.completion.selected() {
            self.choose(index, window, cx);
        } else {
            self.invalidate(false);
            cx.notify();
        }
        true
    }
    fn choose(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(value) = self.completion.choose(index) {
            if self.input.read(cx).value().as_ref() != value {
                self.apply(value, window, cx);
            }
            if !self.explorer() {
                self.invalidate(false);
            }
            self.input.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }
    fn apply(&mut self, value: String, window: &mut Window, cx: &mut Context<Self>) {
        cx.emit(PathInputEvent::Changed);
        // Preserve native undo and ignore the Change caused by our own replacement.
        self.navigation.replaced(&value);
        self.input
            .update(cx, |input, cx| input.replace_all(value, window, cx));
    }
}

impl PathInput {
    fn render_editor(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let id = if self.explorer() {
            gpui_kit::ElementId::from("explorer-path-editor")
        } else {
            ("path-editor", cx.entity_id()).into()
        };
        div()
            .id(id)
            .test_support()
            .role(gpui_kit::Role::Group)
            .aria_value(self.input.read(cx).value())
            .track_focus(&self.input.read(cx).focus_handle(cx))
            .key_context(KEY_CONTEXT)
            .capture_action(cx.listener(|this, _: &input::IndentInline, window, cx| {
                this.complete(false, window, cx)
            }))
            .capture_action(cx.listener(|this, _: &input::OutdentInline, window, cx| {
                this.complete(true, window, cx)
            }))
            .capture_action(cx.listener(|this, _: &input::Enter, window, cx| {
                if this.explorer() {
                    this.submit(window, cx);
                } else if this.accept_suggestion(window, cx) {
                    cx.stop_propagation();
                } else {
                    cx.propagate();
                }
            }))
            .capture_action(cx.listener(|this, _: &input::Escape, window, cx| {
                if this.explorer() {
                    this.escape(window, cx);
                } else if this.popup_visible() {
                    cx.stop_propagation();
                    this.invalidate(false);
                    cx.notify();
                } else {
                    cx.propagate();
                }
            }))
            .capture_action(
                cx.listener(|this, _: &input::MoveUp, window, cx| this.arrow(true, window, cx)),
            )
            .capture_action(
                cx.listener(|this, _: &input::MoveDown, window, cx| this.arrow(false, window, cx)),
            )
            .when(
                matches!(self.presentation, Presentation::Inline(..)),
                |view| view.size_full(),
            )
            .child(self.editor_control(cx))
    }

    fn editor_control(&self, cx: &App) -> Input {
        let input = Input::new(&self.input).readonly(self.navigation.navigating());
        match &self.presentation {
            Presentation::Inline(id, label) => input
                .id(*id)
                .aria_label(*label)
                .xsmall()
                .appearance(false)
                .p_0()
                .size_full()
                .text_xs()
                .text_color(cx.theme().primary),
            Presentation::Explorer => path_metrics(input.small()),
            Presentation::Field(Some(configure)) => configure(input, cx),
            Presentation::Field(None) => input,
        }
    }
    fn render_display(
        &self,
        shown: SharedString,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        path_metrics(div())
            .id("explorer-path-display")
            .test_support()
            .w_full()
            .min_w_0()
            .border_1()
            .border_color(cx.theme().transparent)
            .rounded_sm()
            .when(self.focus.is_focused(window), |path| {
                path.bg(cx.theme().accent).border_color(cx.theme().primary)
            })
            .text_color(cx.theme().foreground)
            .overflow_hidden()
            .text_ellipsis()
            .when(!self.navigation.navigating(), |path| {
                path.cursor_text().hover(|path| path.bg(cx.theme().accent))
            })
            .on_click(cx.listener(|this, _, window, cx| this.edit(window, cx)))
            .aria_value(shown.clone())
            .track_focus(&self.focus)
            .child(shown)
    }
}

impl Focusable for PathInput {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if self.navigation.editing() {
            self.input.read(cx).focus_handle(cx)
        } else {
            self.focus.clone()
        }
    }
}
impl Render for PathInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.explorer() {
            return div()
                .w_full()
                .min_w_0()
                .when(!self.field_mode(), |view| view.h_full())
                .child(self.render_editor(cx))
                .children(self.render_popup(window, cx))
                .into_any_element();
        }
        let shown: SharedString = self
            .location
            .directory()
            .map(|directory| match directory {
                Directory::Local(path) => path.display().to_string(),
                Directory::Remote(path) => path.clone(),
            })
            .unwrap_or_default()
            .into();
        v_flex()
            .id("explorer-path")
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|this, event: &gpui_kit::KeyDownEvent, window, cx| {
                    if !this.navigation.editing()
                        && matches!(event.keystroke.key.as_str(), "enter" | "space")
                    {
                        cx.stop_propagation();
                        this.edit(window, cx);
                    }
                }),
            )
            .w_full()
            .min_w_0()
            .min_h_0()
            .gap_1()
            .when(self.location.directory().is_some(), |view| {
                if self.navigation.editing() {
                    view.child(self.render_editor(cx))
                } else {
                    view.child(self.render_display(shown, window, cx))
                }
            })
            .children(self.render_popup(window, cx))
            .when_some(self.navigation.visible_error(), |view, error| {
                view.child(
                    div()
                        .id("explorer-path-error")
                        .test_support()
                        .text_xs()
                        .text_color(cx.theme().danger)
                        .aria_label(error.clone())
                        .child(error),
                )
            })
            .into_any_element()
    }
}

pub fn install_bindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", input::IndentInline, Some(KEY_CONTEXT)),
        KeyBinding::new("shift-tab", input::OutdentInline, Some(KEY_CONTEXT)),
        KeyBinding::new(
            "enter",
            input::Enter {
                shift: false,
                secondary: false,
            },
            Some(KEY_CONTEXT),
        ),
        KeyBinding::new("escape", input::Escape, Some(KEY_CONTEXT)),
        KeyBinding::new("up", input::MoveUp, Some(KEY_CONTEXT)),
        KeyBinding::new("down", input::MoveDown, Some(KEY_CONTEXT)),
    ]);
}
