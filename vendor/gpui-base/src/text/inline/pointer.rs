// Nocterm modifications, licensed under the upstream Apache-2.0 license.

use std::{
    ops::Range,
    rc::Rc,
    sync::{Arc, Mutex},
};

use gpui::{
    App, Bounds, ClickEvent, CursorStyle, Hitbox, MouseButton, MouseClickEvent, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, TextLayout, Window,
};

use crate::{
    GlobalState, TextSelection,
    text::TextViewMultiClickKind,
    text::node::LinkMark,
    text::text_view::{LinkClickHandlerFn, handle_link_click},
};

use super::{InlineState, geometry::selection_for_multi_click};

/// The geometry and callbacks used to install one inline's pointer handlers.
pub(super) struct InlinePointer<'a> {
    pub(super) hitbox: &'a Hitbox,
    pub(super) text_layout: &'a TextLayout,
    pub(super) inline_state: &'a Arc<Mutex<InlineState>>,
    pub(super) text: &'a SharedString,
    pub(super) links: &'a Rc<Vec<(Range<usize>, LinkMark)>>,
    pub(super) link_click_handler: &'a Option<Arc<LinkClickHandlerFn>>,
    pub(super) line_bounds: Option<Bounds<Pixels>>,
}

impl InlinePointer<'_> {
    pub(super) fn register(
        self,
        is_selectable: bool,
        is_selection: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Self {
            hitbox,
            text_layout,
            inline_state,
            text,
            links,
            link_click_handler,
            line_bounds,
        } = self;
        let has_links = !links.is_empty();
        let current_view = window.current_view();
        let text_view_state = GlobalState::global(cx).text_view_state().cloned();
        if is_selection || is_selectable {
            window.set_cursor_style(CursorStyle::IBeam, hitbox);
        }

        // link cursor pointer
        let hovered_link = has_links
            .then(|| link_for_position(text_layout, links, window.mouse_position()))
            .flatten()
            .map(|(range, _)| range.clone());
        if hovered_link.is_some() {
            window.set_cursor_style(CursorStyle::PointingHand, hitbox);
        }

        if is_selectable {
            window.on_mouse_event({
                let hitbox = hitbox.clone();
                let text_layout = text_layout.clone();
                let inline_state = inline_state.clone();
                let text = text.clone();
                let text_view_state = text_view_state.clone();
                move |event: &MouseDownEvent, phase, window, cx| {
                    if !phase.bubble()
                        || !hitbox.is_hovered(window)
                        || event.button != MouseButton::Left
                    {
                        return;
                    }

                    if event.click_count == 3
                        && let Some(line_bounds) = line_bounds
                    {
                        GlobalState::suppress_text_selection(cx);
                        if let Some(view) = &text_view_state {
                            view.update(cx, |state, cx| {
                                state.set_multi_click_line(line_bounds, cx)
                            });
                        }
                        cx.notify(current_view);
                        return;
                    }

                    // A finger selects read-only text with a long press only;
                    // a double tap selects nothing here, neither the mouse's
                    // plain word nor the window layer's touch selection. The
                    // handles and the menu on a double tap belong to `Input`.
                    if event.click_count == 2 && GlobalState::is_touch_press(cx) {
                        GlobalState::suppress_text_selection(cx);
                        return;
                    }

                    let kind = match event.click_count {
                        2 => TextViewMultiClickKind::Word,
                        3 => TextViewMultiClickKind::Paragraph,
                        _ => return,
                    };

                    let Some(range) = selection_for_multi_click(
                        &text,
                        &text_layout,
                        hitbox.bounds,
                        event.position,
                        kind,
                    ) else {
                        return;
                    };

                    let selected_text = text[range.clone()].to_string();

                    // This renderer owns multi-click selection. Prevent the
                    // window selection layer from handling the same press.
                    GlobalState::suppress_text_selection(cx);

                    if let Ok(mut inline_state) = inline_state.lock() {
                        inline_state.selection = Some(range.into());
                    }
                    if let Some(text_view_state) = &text_view_state {
                        text_view_state.update(cx, |state, cx| {
                            state.set_multi_click_selection(
                                event.position,
                                kind,
                                selected_text,
                                cx,
                            );
                        });
                    }
                    cx.notify(current_view);
                }
            });
        }

        // Mouse move: repaint only when the pointer enters, leaves or moves
        // between links, so the link cursor follows it. Hovering plain text
        // changes nothing painted.
        if has_links {
            let observer = text_view_state
                .as_ref()
                .and_then(|state| state.read(cx).link_hit_observer.clone());
            if let Some(observer) = observer.clone() {
                let hitbox = hitbox.clone();
                let text_layout = text_layout.clone();
                let links = links.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, _| {
                    if phase.bubble()
                        && hitbox.is_hovered(window)
                        && let Some((_, link)) =
                            link_for_position(&text_layout, &links, event.position)
                    {
                        observer(&link.url, Some(event.button));
                    }
                });
            }
            window.on_mouse_event({
                let hitbox = hitbox.clone();
                let text_layout = text_layout.clone();
                let links = links.clone();
                let mut hovered_link = hovered_link;
                move |event: &MouseMoveEvent, phase, window, cx| {
                    if !phase.bubble() || !hitbox.is_hovered(window) {
                        return;
                    }

                    let hit = link_for_position(&text_layout, &links, event.position);
                    if let (Some(observer), Some((_, link))) = (&observer, hit) {
                        observer(&link.url, None);
                    }
                    let updated = hit.map(|(range, _)| range.clone());
                    if hovered_link != updated {
                        hovered_link = updated;
                        cx.notify(current_view);
                    }
                }
            });
        }

        if has_links && !is_selection {
            // click to open link
            window.on_mouse_event({
                let links = links.clone();
                let text_layout = text_layout.clone();
                let hitbox = hitbox.clone();
                let text_view_state = text_view_state.clone();
                let link_click_handler = link_click_handler.clone();

                move |event: &MouseUpEvent, phase, window, cx| {
                    if !phase.bubble() || !hitbox.is_hovered(window) {
                        return;
                    }
                    if text_view_state
                        .as_ref()
                        .is_some_and(|state| state.read(cx).has_selection(cx))
                    {
                        return;
                    }

                    if let Some((_, link)) = link_for_position(&text_layout, &links, event.position)
                    {
                        TextSelection::end(window, cx);
                        cx.stop_propagation();
                        let click = ClickEvent::Mouse(MouseClickEvent {
                            down: MouseDownEvent {
                                button: event.button,
                                position: event.position,
                                modifiers: event.modifiers,
                                click_count: event.click_count,
                                first_mouse: false,
                            },
                            up: event.clone(),
                        });
                        handle_link_click(&link_click_handler, link.url.clone(), click, window, cx);
                    }
                }
            });
        }
    }
}

/// Get link at given mouse position.
fn link_for_position<'a>(
    layout: &TextLayout,
    links: &'a [(Range<usize>, LinkMark)],
    position: Point<Pixels>,
) -> Option<&'a (Range<usize>, LinkMark)> {
    let offset = layout.index_for_position(position).ok()?;
    links.iter().find(|(range, _)| range.contains(&offset))
}
