//! The actual composer control and its disposable edit, command and queue presentation.
mod commands;
use super::{AgentPanel, commands::CommandState};
use gpui_kit::{
    App, AppContext as _, Context, Entity, EntityId, FocusHandle, Focusable as _, SharedString,
    Subscription, Task, Window,
    component::input::{InputEvent, Textarea, TextareaState},
};
use std::{cell::RefCell, rc::Rc, sync::Arc};

#[derive(Clone)]
pub(super) struct InputTicket {
    revision: u64,
    reset: Rc<()>,
}
impl PartialEq for InputTicket {
    fn eq(&self, other: &Self) -> bool {
        self.revision == other.revision && Rc::ptr_eq(&self.reset, &other.reset)
    }
}
impl Eq for InputTicket {}
struct InputGeneration {
    observed: u64,
    reset: Rc<()>,
    fenced: bool,
}
impl Default for InputGeneration {
    fn default() -> Self {
        Self {
            observed: 0,
            reset: Rc::new(()),
            fenced: false,
        }
    }
}
/// The composer's input was replaced since its text was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("The composer changed meanwhile.")]
pub(super) struct StaleInput;

impl InputGeneration {
    fn ticket(&mut self, revision: u64) -> Result<InputTicket, StaleInput> {
        // The native counter wraps. Once an observed generation regresses,
        // only a new input instance can restore this fence.
        self.fenced |= revision < self.observed;
        self.observed = self.observed.max(revision);
        if self.fenced {
            return Err(StaleInput);
        }
        Ok(InputTicket {
            revision,
            reset: self.reset.clone(),
        })
    }
}

#[derive(Clone)]
pub(super) struct ComposerBinding {
    chat: EntityId,
    identity: Arc<()>,
}
impl ComposerBinding {
    fn same(&self, other: &Self) -> bool {
        self.chat == other.chat && Arc::ptr_eq(&self.identity, &other.identity)
    }
}
#[derive(Default)]
struct ComposerState {
    edit: Option<QueueEdit>,
    loading: Option<(EntityId, String)>,
    revision: u64,
    image_preparation: Option<Task<()>>,
}
struct QueueEdit {
    chat: EntityId,
    id: u64,
    draft: String,
    ready: bool,
    preparation: Option<Task<()>>,
}
pub(super) struct EditRestoration {
    chat: EntityId,
    draft: String,
}
impl EditRestoration {
    pub(super) fn into_parts(self) -> (EntityId, String) {
        (self.chat, self.draft)
    }
}
pub(super) struct ComposerView {
    input: Entity<TextareaState>,
    queue_open: bool,
    state: ComposerState,
    commands: CommandState,
    _bindings: Vec<Subscription>,
    binding: Option<ComposerBinding>,
    input_generation: RefCell<InputGeneration>,
}
impl ComposerView {
    pub(super) fn new(window: &mut Window, cx: &mut Context<AgentPanel>) -> Self {
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 10)
                .submit_on_enter(true)
                .placeholder("Ask about your terminals…")
        });
        let submit = cx.subscribe_in(&input, window, |panel, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { shift: false, .. }) {
                panel.submit_composer(window, cx);
            }
        });
        let observe = cx.observe_in(&input, window, |panel, _, window, cx| {
            panel.on_composer_input_changed(window, cx)
        });
        Self {
            input,
            queue_open: false,
            state: ComposerState::default(),
            commands: CommandState::default(),
            _bindings: vec![submit, observe],
            binding: None,
            input_generation: RefCell::new(InputGeneration::default()),
        }
    }
    pub(super) fn text(&self, cx: &App) -> SharedString {
        self.input.read(cx).value()
    }
    pub(super) fn focus(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
    pub(super) fn set_text(
        &self,
        text: impl Into<gpui_kit::component::input::InputContent>,
        window: &mut Window,
        cx: &mut Context<AgentPanel>,
    ) {
        self.input
            .update(cx, |input, cx| input.set_value(text, window, cx));
    }
    pub(super) fn textarea(&self) -> Textarea {
        Textarea::new(&self.input)
    }
    pub(super) fn revision(&self) -> u64 {
        self.state.revision
    }
    pub(super) fn input_ticket(&self, cx: &App) -> Result<InputTicket, StaleInput> {
        let revision = self.input.read(cx).document_revision();
        self.input_generation.borrow_mut().ticket(revision)
    }
    pub(super) fn input_current(&self, ticket: &InputTicket, cx: &App) -> bool {
        self.input_ticket(cx)
            .is_ok_and(|current| &current == ticket)
    }
    pub(super) fn editing(&self) -> bool {
        self.state.edit.is_some()
    }
    pub(super) fn editing_id(&self) -> Option<u64> {
        self.state.edit.as_ref().map(|edit| edit.id)
    }
    pub(super) fn editing_chat(&self) -> Option<EntityId> {
        self.state.edit.as_ref().map(|edit| edit.chat)
    }
    pub(super) fn replacement_for(&self, chat: EntityId) -> Option<u64> {
        self.state
            .edit
            .as_ref()
            .filter(|edit| edit.chat == chat)
            .map(|edit| edit.id)
    }
    pub(super) fn preparing(&self) -> bool {
        self.state.image_preparation.is_some() || self.preparing_edit()
    }
    pub(super) fn preparing_edit(&self) -> bool {
        self.state.edit.as_ref().is_some_and(|edit| !edit.ready)
    }
    pub(super) fn original_draft(&self) -> Option<&str> {
        self.state.edit.as_ref().map(|edit| edit.draft.as_str())
    }
    pub(super) fn waiting_for_draft(&self, text: &str) -> bool {
        self.state
            .loading
            .as_ref()
            .is_some_and(|(_, previous)| previous == text)
    }
    fn invalidate(&mut self) {
        self.state.revision = self.state.revision.wrapping_add(1);
        self.state.image_preparation = None;
        if let Some(binding) = &mut self.binding {
            binding.identity = Arc::new(());
        }
    }
    pub(super) fn clear(&mut self) {
        self.input_generation.borrow_mut().reset = Rc::new(());
        self.commands.reset();
        self.state = ComposerState::default();
        self.queue_open = false;
        self.binding = None;
    }
    pub(super) fn leave(&mut self) {
        self.commands.reset();
        self.invalidate();
        self.queue_open = false;
    }
    pub(super) fn take_edit(&mut self) -> Option<EditRestoration> {
        let edit = self.state.edit.take()?;
        self.invalidate();
        Some(EditRestoration {
            chat: edit.chat,
            draft: edit.draft,
        })
    }
    pub(super) fn bind_loading(&mut self, chat: EntityId, cx: &App) -> ComposerBinding {
        let binding = ComposerBinding {
            chat,
            identity: Arc::new(()),
        };
        self.binding = Some(binding.clone());
        self.state.loading = Some((chat, self.text(cx).to_string()));
        binding
    }
    pub(super) fn current(&self, binding: &ComposerBinding) -> bool {
        self.binding
            .as_ref()
            .is_some_and(|current| current.same(binding))
    }
    pub(super) fn finish_loading(
        &mut self,
        binding: &ComposerBinding,
        draft: String,
        archived: bool,
        window: &mut Window,
        cx: &mut Context<AgentPanel>,
    ) -> bool {
        if !self.current(binding) {
            return false;
        }
        self.state.loading = archived.then(|| (binding.chat, String::new()));
        self.set_text(draft, window, cx);
        true
    }
    pub(super) fn draft_changed(&mut self, chat: EntityId, text: &str) -> bool {
        if self.editing() {
            return false;
        }
        if let Some((owner, previous)) = &self.state.loading {
            if *owner != chat || previous == text {
                return false;
            }
            self.state.loading = None;
            self.invalidate();
        }
        true
    }
    pub(super) fn begin_edit(
        &mut self,
        chat: EntityId,
        id: u64,
        draft: String,
        ready: bool,
    ) -> ComposerBinding {
        self.invalidate();
        self.state.loading = None;
        let binding = ComposerBinding {
            chat,
            identity: Arc::new(()),
        };
        self.binding = Some(binding.clone());
        self.state.edit = Some(QueueEdit {
            chat,
            id,
            draft,
            ready,
            preparation: None,
        });
        binding
    }
    pub(super) fn install_edit_preparation(
        &mut self,
        binding: &ComposerBinding,
        id: u64,
        task: Task<()>,
    ) {
        if self.current(binding)
            && let Some(edit) = self.state.edit.as_mut().filter(|edit| edit.id == id)
        {
            edit.preparation = Some(task);
        }
    }
    pub(super) fn edit_preparation_current(&self, binding: &ComposerBinding, id: u64) -> bool {
        self.current(binding)
            && self
                .state
                .edit
                .as_ref()
                .is_some_and(|edit| edit.id == id && !edit.ready)
    }
    pub(super) fn edit_images_accepted(&mut self, binding: &ComposerBinding, id: u64) {
        if self.current(binding)
            && let Some(edit) = self.state.edit.as_mut().filter(|edit| edit.id == id)
        {
            edit.ready = true;
        }
    }
    pub(super) fn prepare_images(&mut self, chat: EntityId) -> ComposerBinding {
        match self.binding.as_ref().filter(|binding| binding.chat == chat) {
            Some(binding) => binding.clone(),
            None => {
                let binding = ComposerBinding {
                    chat,
                    identity: Arc::new(()),
                };
                self.binding = Some(binding.clone());
                binding
            }
        }
    }
    pub(super) fn install_image_preparation(&mut self, task: Task<()>) {
        self.state.image_preparation = Some(task);
    }
    pub(super) fn images_completed(&mut self, binding: &ComposerBinding) -> bool {
        if !self.current(binding) {
            return false;
        }
        self.state.image_preparation.take().is_some()
    }
    pub(super) fn queue_open(&self) -> bool {
        self.queue_open
    }
    pub(super) fn open_queue(&mut self) {
        self.queue_open = true;
    }
    pub(super) fn toggle_queue(&mut self) {
        self.queue_open = !self.queue_open;
    }
}

impl ComposerView {
    pub(super) fn command_menu(
        &mut self,
        thread: Option<Entity<crate::thread::AgentThread>>,
        window: &mut Window,
        cx: &mut Context<AgentPanel>,
    ) -> Option<gpui_kit::AnyElement> {
        if !self.focus(cx).is_focused(window) {
            return None;
        }
        let commands = thread
            .as_ref()
            .map(|thread| self.command_matches(thread.read(cx).configuration().commands(), cx))
            .unwrap_or_default();
        if commands.is_empty() {
            return None;
        }
        let scroll = self.command_list_state(&commands);
        let thread = thread?;
        let origin = super::commands::CommandOrigin::new(
            thread.entity_id(),
            thread.read(cx).configuration().commands_revision(),
        );
        let rows = commands
            .into_iter()
            .map(|i| thread.read(cx).configuration().commands()[i].clone())
            .collect();
        Some(super::commands::CommandRenderer::list(
            scroll,
            rows,
            self.selected_command(),
            origin,
            cx,
        ))
    }
}
