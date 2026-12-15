//! One context menu for the virtual transcript. Rows and Markdown runs report
//! hits while the event bubbles, before the menu builder reads them.
use super::{
    AgentPanel,
    message_actions::{CopyExtent, MessageCopy},
    message_list::{ActiveListBinding, MessageList},
};
use gpui_kit::{
    AnyElement, App, Bounds, ClipboardItem, Context, Div, Entity, MouseButton, Pixels, Point,
    SharedString, Stateful, Subscription, TestSupportExt as _, WeakEntity, Window,
    base::{Align, POPUP_PRIORITY, Placement, Positioner},
    component::{
        ActiveTheme as _,
        menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
        message_scroller::MessageScrollerState,
        text::TextViewState,
    },
    deferred, div, point,
    prelude::*,
    px, size,
};
use nocterm_ai::{model::content::Content, thread::Entry};
use nocterm_ui::IconName;
use std::{cell::Cell, rc::Rc};

#[derive(Default)]
struct Hits {
    row: Cell<Option<usize>>,
    pressed: Cell<Option<SharedString>>,
    hovered: Cell<Option<SharedString>>,
}

pub(super) struct MessageMenu {
    hits: Rc<Hits>,
    preview: Entity<LinkPreview>,
    scroller: Entity<MessageScrollerState>,
}

impl MessageMenu {
    pub(super) fn new(scroller: &Entity<MessageScrollerState>, cx: &mut App) -> Self {
        Self {
            hits: Rc::default(),
            preview: cx.new(|cx: &mut Context<LinkPreview>| LinkPreview {
                destination: None,
                _scroll: cx.observe(scroller, |preview, _, cx| preview.dismiss(cx)),
            }),
            scroller: scroller.clone(),
        }
    }

    pub(super) fn reset(&self, cx: &mut App) {
        self.hits.clear();
        LinkPreview::hide(&self.preview, cx);
    }

    pub(super) fn observe_links(&self, view: TextViewState) -> TextViewState {
        let hits = self.hits.clone();
        view.on_link_hit(move |url, button| match button {
            Some(MouseButton::Right) => hits.pressed.set(Some(url.clone())),
            None => hits.hovered.set(Some(url.clone())),
            _ => {}
        })
    }

    pub(super) fn row(&self, row: Stateful<Div>, index: usize) -> Stateful<Div> {
        let hits = self.hits.clone();
        row.on_mouse_down(MouseButton::Right, move |_, _, _| hits.row.set(Some(index)))
    }

    pub(super) fn attach(
        area: Stateful<Div>,
        messages: &MessageList,
        cx: &Context<AgentPanel>,
    ) -> AnyElement {
        let area = area.test_support();
        let Some(binding) = messages.binding() else {
            return area.into_any_element();
        };
        let Some(thread) = messages.thread_for(&binding) else {
            return area.into_any_element();
        };
        let session = MenuSession {
            panel: cx.weak_entity(),
            generation: thread.read(cx).document().transcript_generation(),
            binding,
        };
        let state = messages.menu();
        let press = state.hits.clone();
        let motion = state.hits.clone();
        let hits = state.hits.clone();
        let preview = state.preview.clone();
        let hover = preview.clone();
        let exit = preview.clone();
        area.child(state.preview.clone())
            .capture_any_mouse_down(move |_, _, cx| {
                press.clear();
                LinkPreview::hide(&preview, cx);
            })
            .on_mouse_move(move |event, _, cx| {
                let url = motion
                    .hovered
                    .take()
                    .filter(|_| event.pressed_button.is_none());
                LinkPreview::show(&hover, url, event.position, cx);
            })
            .on_hover(move |inside, _, cx| {
                if !*inside {
                    LinkPreview::hide(&exit, cx);
                }
            })
            .context_menu(move |menu, _, cx| {
                let Some(owner) = session.panel.upgrade() else {
                    return menu;
                };
                let messages = &owner.read(cx).messages;
                let Some(thread) = messages.thread_for(&session.binding) else {
                    return menu;
                };
                let thread = thread.read(cx);
                if thread.document().transcript_generation() != session.generation {
                    return menu;
                }
                session.open(menu, messages, &thread.transcript().entries, &hits, cx)
            })
            .into_any_element()
    }
}

impl Hits {
    fn clear(&self) {
        self.row.take();
        self.pressed.take();
        self.hovered.take();
    }
}

#[derive(Clone)]
struct MenuSession {
    panel: WeakEntity<AgentPanel>,
    generation: u64,
    binding: ActiveListBinding,
}

impl MenuSession {
    fn open(
        &self,
        mut menu: PopupMenu,
        messages: &MessageList,
        entries: &[Entry],
        hits: &Hits,
        cx: &App,
    ) -> PopupMenu {
        let viewport = messages.menu().scroller.read(cx);
        let top = viewport.logical_scroll_top();
        let scrolled = viewport.is_scrolled_up();
        let anchors = messages.anchors();
        let clicked = hits.row.take();
        let row = clicked.unwrap_or_else(|| {
            if scrolled {
                top.item_ix
            } else {
                entries.len().saturating_sub(1)
            }
        });
        let (index, label, extent) = match entries.get(row) {
            Some(Entry::User(parts)) if clicked.is_some() => {
                let text = parts.iter().any(|part| matches!(part, Content::Text(_)));
                (
                    row,
                    "Copy message",
                    text.then_some(CopyExtent::UserParts(parts.len())),
                )
            }
            _ => {
                let index = anchors.response_for(row).unwrap_or(row);
                let extent = match entries.get(index) {
                    Some(Entry::Agent(text)) => Some(CopyExtent::AgentBytes(text.len())),
                    _ => None,
                };
                (index, "Copy response", extent)
            }
        };
        menu = menu.item(self.copy_item(label, index, extent));
        if let Some(url) = hits.pressed.take() {
            let session = self.clone();
            menu = menu.item(
                PopupMenuItem::new("Copy link")
                    .icon(IconName::ArrowUpRight)
                    .on_click(move |_, _, cx| {
                        if session.current(cx).is_some() {
                            cx.write_to_clipboard(ClipboardItem::new_string(url.to_string()));
                        }
                    }),
            );
        }
        let previous = anchors.previous_response(index).map(Jump::Row);
        let first = anchors.first(top).map(Jump::Row);
        menu = menu
            .separator()
            .item(self.jump("Previous response", IconName::ArrowUp, previous))
            .item(self.jump("Top of chat", IconName::ChevronsUp, first));
        if scrolled {
            menu = menu.item(self.jump("Jump to latest", IconName::ArrowDown, Some(Jump::Latest)));
        }
        menu
    }

    fn copy_item(
        &self,
        label: &'static str,
        index: usize,
        extent: Option<CopyExtent>,
    ) -> PopupMenuItem {
        let copy = extent.map(|extent| {
            MessageCopy::new(Some(self.binding.clone()), self.generation, index, extent)
        });
        let panel = self.panel.clone();
        PopupMenuItem::new(label)
            .icon(IconName::Copy)
            .disabled(copy.is_none())
            .on_click(move |_, _, cx| {
                if let Some(copy) = &copy {
                    let _ = panel.update(cx, |panel, cx| copy.copy(panel, cx));
                }
            })
    }

    fn current(&self, cx: &App) -> Option<Entity<MessageScrollerState>> {
        let panel = self.panel.upgrade()?;
        let messages = &panel.read(cx).messages;
        let thread = messages.thread_for(&self.binding)?;
        (thread.read(cx).document().transcript_generation() == self.generation)
            .then(|| messages.menu().scroller.clone())
    }

    fn jump(&self, label: &'static str, icon: IconName, target: Option<Jump>) -> PopupMenuItem {
        let session = self.clone();
        PopupMenuItem::new(label)
            .icon(icon)
            .disabled(target.is_none())
            .on_click(move |_, _, cx| {
                if let (Some(scroller), Some(target)) = (session.current(cx), target) {
                    scroller.update(cx, |list, cx| match target {
                        Jump::Row(index) => {
                            list.scroll_to_item(index, cx);
                        }
                        Jump::Latest => list.scroll_to_end(cx),
                    });
                }
            })
    }
}

#[derive(Clone, Copy)]
enum Jump {
    Row(usize),
    Latest,
}

/// A separate, non-occluding layer. Motion within the same line of a link
/// leaves the preview in place and never invalidates the transcript.
struct LinkPreview {
    destination: Option<(SharedString, Point<Pixels>)>,
    _scroll: Subscription,
}

impl LinkPreview {
    fn show(view: &Entity<Self>, url: Option<SharedString>, at: Point<Pixels>, cx: &mut App) {
        let Some(url) = url else {
            return Self::hide(view, cx);
        };
        if let Some((shown, origin)) = &view.read(cx).destination
            && shown.as_ptr() == url.as_ptr()
            && shown.len() == url.len()
            && (at.y - origin.y).abs() < px(10.)
        {
            return;
        }
        view.update(cx, |this, cx| {
            this.destination = Some((url, at));
            cx.notify();
        });
    }

    fn hide(view: &Entity<Self>, cx: &mut App) {
        if view.read(cx).destination.is_some() {
            view.update(cx, Self::dismiss);
        }
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        if self.destination.take().is_some() {
            cx.notify();
        }
    }
}

impl Render for LinkPreview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div().absolute().size_0();
        let Some((url, at)) = &self.destination else {
            return root;
        };
        let viewport = window.viewport_size();
        if viewport.height < px(120.) || viewport.width < px(100.) {
            return root;
        }
        // Keep shaping bounded even for data URLs. Copy uses the complete destination.
        let mut label: String = url.chars().take(256).collect();
        if label.len() < url.len() {
            label.push('…');
        }
        let label = SharedString::from(label);
        let surface = div()
            .id("agent-link-preview")
            .test_support()
            .aria_label(label.clone())
            .max_w((viewport.width * 0.6).min(px(480.)))
            .max_h(px(40.))
            .truncate()
            .text_xs()
            .px_2()
            .py_1()
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .border_1()
            .border_color(cx.theme().border)
            .rounded_md()
            .shadow_md()
            .child(label);
        // Include cursor clearance when choosing which side actually fits.
        let pointer = Bounds::new(*at - point(px(0.), px(20.)), size(px(1.), px(40.)));
        root.child(
            deferred(
                Positioner::side(pointer)
                    .placement(Placement::Bottom)
                    .align(Align::Start)
                    .margin(px(8.))
                    .child(surface),
            )
            .with_priority(POPUP_PRIORITY),
        )
    }
}
