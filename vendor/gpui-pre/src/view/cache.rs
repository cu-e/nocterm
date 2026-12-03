//! Layout and frame replay for stateful cached views.

// Nocterm: accessible frames need to visit each view's accessibility elements.

use crate::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, EntityId, GlobalElementId, LayoutId,
    PaintIndex, Pixels, PrepaintStateIndex, Size, Style, StyleRefinement, TextStyle, Window,
};
use collections::FxHashSet;
use refineable::Refineable;
use std::{mem, ops::Range};

use super::ViewLayout;

struct ViewElementState {
    /// Nocterm: a view cached to its content was drawn at a size its content does not
    /// fit, so the next frame lays its content out again.
    misfit: bool,
    /// Nocterm: the draw that last painted this view. Its ranges index the frame
    /// drawn last only if that draw painted it; a reused ancestor copies a nested
    /// view's output without visiting it, which leaves its ranges stale.
    painted_in: u64,
    /// Nocterm: the cached views prepainted inside this one, at any depth. Reusing this
    /// view copies their output without visiting them, so their ranges move with it.
    nested: Vec<GlobalElementId>,
    prepaint_range: Range<PrepaintStateIndex>,
    paint_range: Range<PaintIndex>,
    cache_key: ViewElementCacheKey,
    accessed_entities: FxHashSet<EntityId>,
}

struct ViewElementCacheKey {
    bounds: Bounds<Pixels>,
    content_mask: ContentMask<Pixels>,
    text_style: TextStyle,
}

#[inline(never)]
pub(super) fn request_layout_view(
    entity_id: EntityId,
    global_id: Option<&GlobalElementId>,
    cached_style: Option<&StyleRefinement>,
    to_content: bool,
    window: &mut Window,
    cx: &mut App,
    render: &mut dyn FnMut(&mut Window, &mut App) -> AnyElement,
) -> (LayoutId, ViewLayout) {
    window.with_rendered_view(entity_id, |window| {
        let caching_disabled = window.is_inspector_picking(cx);
        match cached_style {
            Some(style) if !caching_disabled => {
                let mut root_style = Style::default();
                root_style.refine(style);
                if to_content {
                    match reusable_size(entity_id, global_id, window) {
                        // Reused: the auto axes keep the size the content last took.
                        Some(size) => {
                            if style.size.width.is_none() {
                                root_style.size.width = size.width.into();
                            }
                            if style.size.height.is_none() {
                                root_style.size.height = size.height.into();
                            }
                        }
                        // Drawn again: the content lays itself out, as an uncached
                        // view's does, and its size is what later frames keep.
                        None => {
                            // Uncached children render during layout. Keep their
                            // dependencies so replay can still receive their notifications.
                            let ((layout_id, element), read) = cx.detect_accessed_entities(|cx| {
                                let mut element = render(window, cx);
                                let layout_id = element.request_layout(window, cx);
                                (layout_id, element)
                            });
                            return (
                                layout_id,
                                ViewLayout {
                                    element: Some(element),
                                    fresh: Some(read),
                                },
                            );
                        }
                    }
                }
                let layout_id = window.request_layout(root_style, None, cx);
                (
                    layout_id,
                    ViewLayout {
                        element: None,
                        fresh: None,
                    },
                )
            }
            _ => {
                let mut element = render(window, cx);
                let layout_id = element.request_layout(window, cx);
                (
                    layout_id,
                    ViewLayout {
                        element: Some(element),
                        fresh: None,
                    },
                )
            }
        }
    })
}

/// Nocterm: the size a view cached to its content keeps in a frame that can reuse it:
/// the last draw painted it at a size its content fit, nothing notified it since and
/// the window is not refreshing.
fn reusable_size(
    entity_id: EntityId,
    global_id: Option<&GlobalElementId>,
    window: &mut Window,
) -> Option<Size<Pixels>> {
    if window.dirty_views.contains(&entity_id) || window.refreshing {
        return None;
    }
    let generation = window.draw_generation;
    let mut size = None;
    window.update_unvisited_element_state(global_id?, |state: &mut ViewElementState| {
        if state.painted_in + 1 == generation && !state.misfit {
            size = Some(state.cache_key.bounds.size);
        }
    });
    size
}

#[inline(never)]
pub(super) fn prepaint_view(
    entity_id: EntityId,
    global_id: Option<&GlobalElementId>,
    bounds: Bounds<Pixels>,
    (element, fresh, content_axes): (
        &mut Option<AnyElement>,
        Option<FxHashSet<EntityId>>,
        Option<Size<bool>>,
    ),
    window: &mut Window,
    cx: &mut App,
    render: &mut dyn FnMut(&mut Window, &mut App) -> AnyElement,
) -> Option<AnyElement> {
    window.set_view_id(entity_id);
    window.with_rendered_view(entity_id, |window| {
        if let Some(element) = element.take() {
            return match fresh {
                Some(read) => Some(prepaint_laid_out(
                    element, read, global_id, bounds, window, cx,
                )),
                None => {
                    let mut element = element;
                    element.prepaint(window, cx);
                    Some(element)
                }
            };
        }

        window.with_element_state::<ViewElementState, _>(
            global_id.unwrap(),
            |element_state, window| {
                let content_mask = window.content_mask();
                let text_style = window.text_style();

                // Replay restores pixels and input dispatch, but the per-frame
                // accessibility tree and its action listeners are rebuilt by
                // prepainting and painting the live elements.
                if !window.is_a11y_active()
                    && let Some(mut element_state) = element_state
                    && element_state.cache_key.bounds == bounds
                    && element_state.cache_key.content_mask == content_mask
                    && element_state.cache_key.text_style == text_style
                    && !window.dirty_views.contains(&entity_id)
                    && !window.refreshing
                    && element_state.painted_in + 1 == window.draw_generation
                {
                    let prepaint_start = window.prepaint_index();
                    window.reuse_prepaint(element_state.prepaint_range.clone());
                    cx.entities
                        .extend_accessed(&element_state.accessed_entities);
                    let prepaint_end = window.prepaint_index();
                    let previous = mem::replace(
                        &mut element_state.prepaint_range,
                        prepaint_start..prepaint_end,
                    );
                    for nested in &element_state.nested {
                        window.update_unvisited_element_state(
                            nested,
                            |state: &mut ViewElementState| {
                                state.prepaint_range = state
                                    .prepaint_range
                                    .start
                                    .shifted(&previous.start, &element_state.prepaint_range.start)
                                    ..state.prepaint_range.end.shifted(
                                        &previous.start,
                                        &element_state.prepaint_range.start,
                                    );
                            },
                        );
                    }
                    report_nested(window, global_id.unwrap(), &element_state.nested);

                    return (None, element_state);
                }

                // Nocterm: a cached view drawn again keeps the window's refresh state, so
                // the cached views nested in it are reused unless they or what they read
                // changed. Forcing them to draw (upstream) made one notified leaf redraw
                // every cached view under each of its cached ancestors.
                let prepaint_start = window.prepaint_index();
                window.cached_view_scopes.push(Vec::new());
                let (element, accessed_entities) = cx.detect_accessed_entities(|cx| {
                    let mut element = render(window, cx);
                    let size = element.layout_as_root(
                        Size::<AvailableSpace>::from(bounds.size),
                        window,
                        cx,
                    );
                    element.prepaint_at(bounds.origin, window, cx);
                    (element, size)
                });
                let (element, size) = element;
                // Nocterm: a view cached to its content drawn at a kept size its content
                // no longer fits lays its content out again next frame.
                let misfit = content_axes.is_some_and(|axes| {
                    (axes.width && size.width != bounds.size.width)
                        || (axes.height && size.height != bounds.size.height)
                });
                if misfit {
                    window.request_animation_frame();
                }
                let nested = window.cached_view_scopes.pop().unwrap_or_default();
                report_nested(window, global_id.unwrap(), &nested);

                let prepaint_end = window.prepaint_index();

                (
                    Some(element),
                    ViewElementState {
                        misfit,
                        painted_in: 0,
                        nested,
                        accessed_entities,
                        prepaint_range: prepaint_start..prepaint_end,
                        paint_range: PaintIndex::default()..PaintIndex::default(),
                        cache_key: ViewElementCacheKey {
                            bounds,
                            content_mask,
                            text_style,
                        },
                    },
                )
            },
        )
    })
}

/// Nocterm: prepaints a view cached to its content that laid its content out this
/// frame, recording what the next frames reuse.
fn prepaint_laid_out(
    mut element: AnyElement,
    mut accessed_entities: FxHashSet<EntityId>,
    global_id: Option<&GlobalElementId>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let global_id = global_id.unwrap();
    window.with_element_state::<ViewElementState, _>(global_id, |_, window| {
        let content_mask = window.content_mask();
        let text_style = window.text_style();
        let prepaint_start = window.prepaint_index();
        window.cached_view_scopes.push(Vec::new());
        let ((), prepaint_entities) = cx.detect_accessed_entities(|cx| {
            element.prepaint(window, cx);
        });
        accessed_entities.extend(prepaint_entities);
        let nested = window.cached_view_scopes.pop().unwrap_or_default();
        report_nested(window, global_id, &nested);
        let prepaint_end = window.prepaint_index();
        (
            element,
            ViewElementState {
                misfit: false,
                painted_in: 0,
                nested,
                accessed_entities,
                prepaint_range: prepaint_start..prepaint_end,
                paint_range: PaintIndex::default()..PaintIndex::default(),
                cache_key: ViewElementCacheKey {
                    bounds,
                    content_mask,
                    text_style,
                },
            },
        )
    })
}

/// Nocterm: records a prepainted cached view and those nested in it in the enclosing
/// cached view's scope, if any.
fn report_nested(window: &mut Window, global_id: &GlobalElementId, nested: &[GlobalElementId]) {
    if let Some(scope) = window.cached_view_scopes.last_mut() {
        scope.push(global_id.clone());
        scope.extend(nested.iter().cloned());
    }
}

#[inline(never)]
pub(super) fn paint_view(
    entity_id: EntityId,
    cached: bool,
    global_id: Option<&GlobalElementId>,
    element: &mut Option<AnyElement>,
    window: &mut Window,
    cx: &mut App,
) {
    window.with_rendered_view(entity_id, |window| {
        let caching_disabled = window.is_inspector_picking(cx);
        if cached && !caching_disabled {
            window.with_element_state::<ViewElementState, _>(
                global_id.unwrap(),
                |element_state, window| {
                    let mut element_state = element_state.unwrap();

                    let paint_start = window.paint_index();

                    let reused = element.is_none();
                    if let Some(element) = element {
                        element.paint(window, cx);
                    } else {
                        window.reuse_paint(element_state.paint_range.clone());
                    }

                    let paint_end = window.paint_index();
                    let previous =
                        mem::replace(&mut element_state.paint_range, paint_start..paint_end);
                    element_state.painted_in = window.draw_generation;
                    if reused {
                        let generation = window.draw_generation;
                        for nested in &element_state.nested {
                            window.update_unvisited_element_state(
                                nested,
                                |state: &mut ViewElementState| {
                                    state.paint_range = state
                                        .paint_range
                                        .start
                                        .shifted(&previous.start, &element_state.paint_range.start)
                                        ..state.paint_range.end.shifted(
                                            &previous.start,
                                            &element_state.paint_range.start,
                                        );
                                    state.painted_in = generation;
                                },
                            );
                        }
                    }

                    ((), element_state)
                },
            )
        } else {
            element.as_mut().unwrap().paint(window, cx);
        }
    });
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use accesskit::{Action, ActionRequest, Node, NodeId, Role, TreeId};
    use std::{cell::Cell, rc::Rc};

    use crate::{
        AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
        Render, StatefulInteractiveElement as _, StyleRefinement, Styled as _, TestAppContext,
        Window, div, px,
    };

    struct Control {
        renders: Rc<Cell<usize>>,
        clicks: Rc<Cell<usize>>,
    }

    impl Render for Control {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.renders.set(self.renders.get() + 1);
            let clicks = self.clicks.clone();
            div()
                .id("open-control")
                .role(Role::Button)
                .aria_label("Open control")
                .a11y_synthetic_children(|subtree| {
                    let id = subtree.synthetic_node_id("hint");
                    let mut hint = Node::new(Role::Label);
                    hint.set_label("Control hint");
                    assert!(subtree.push_child(id, hint));
                })
                .on_a11y_action(Action::Click, move |_, _, _| clicks.set(clicks.get() + 1))
                .size(px(30.))
        }
    }

    struct Panel(Entity<Control>);

    impl Render for Panel {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("controls")
                .role(Role::Group)
                .aria_label("Controls")
                .child(self.0.clone().cached_to_content(StyleRefinement::default()))
        }
    }

    struct Root(Entity<Panel>);

    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.0
                .clone()
                .cached(StyleRefinement::default().size(px(60.)))
        }
    }

    #[gpui::test]
    fn cached_view_controls_stay_accessible_across_frames(cx: &mut TestAppContext) {
        let rendered = Rc::new(Cell::new(0));
        let clicked = Rc::new(Cell::new(0));
        let window = cx.add_window(|_, cx| {
            let child = cx.new(|_| Control {
                renders: rendered.clone(),
                clicks: clicked.clone(),
            });
            Root(cx.new(|_| Panel(child)))
        });
        let capture = |cx: &mut TestAppContext, activation| {
            cx.update_window(window.into(), |_, window, cx| {
                if let Some(active) = activation {
                    window.a11y.set_test_activation(active);
                }
                window.draw(cx).clear(cx);
                window.debug_a11y_tree_json().map(|dump| {
                    serde_json::from_str::<serde_json::Value>(&dump).unwrap()["nodes"].clone()
                })
            })
            .unwrap()
        };

        assert!(capture(cx, None).is_none());
        let before = rendered.get();
        assert!(before > 0);
        assert!(capture(cx, None).is_none());
        assert_eq!(rendered.get(), before);

        let first = capture(cx, Some(true)).unwrap();
        let labels = first
            .as_object()
            .unwrap()
            .values()
            .filter_map(|node| node["aria"]["label"].as_str())
            .collect::<Vec<_>>();
        assert!(labels.contains(&"Controls"));
        assert!(labels.contains(&"Open control"));
        assert_eq!(capture(cx, None).unwrap(), first);
        assert_eq!(capture(cx, None).unwrap(), first);

        let nodes = first.as_object().unwrap();
        let button = nodes
            .values()
            .find(|node| node["aria"]["label"] == "Open control")
            .unwrap();
        let (hint_id, _hint) = nodes
            .iter()
            .find(|(_, node)| node["aria"]["label"] == "Control hint")
            .unwrap();
        #[cfg(debug_assertions)]
        assert_eq!(_hint["synthetic"], true);
        assert_eq!(button["children"], serde_json::json!([hint_id]));
        let target = NodeId(button["accesskit_id"].as_str().unwrap().parse().unwrap());
        cx.update_window(window.into(), |_, window, cx| {
            window.handle_a11y_action(
                ActionRequest {
                    action: Action::Click,
                    target_tree: TreeId::ROOT,
                    target_node: target,
                    data: None,
                },
                cx,
            );
        })
        .unwrap();
        assert_eq!(clicked.get(), 1);

        let active = rendered.get();
        capture(cx, Some(false));
        capture(cx, None);
        assert_eq!(rendered.get(), active);

        assert_eq!(capture(cx, Some(true)).unwrap(), first);
    }
}
