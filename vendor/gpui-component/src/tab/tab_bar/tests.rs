// Added by Nocterm contributors; see NOCTERM.md. Licensed under Apache-2.0.

use std::{cell::Cell, rc::Rc};

use gpui::{Context, Modifiers, Render, TestAppContext};

use super::*;

struct Harness {
    group_handler: bool,
    disabled: bool,
    child_clicks: Rc<Cell<usize>>,
    group_clicks: Rc<Cell<usize>>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let child_clicks = self.child_clicks.clone();
        let group_clicks = self.group_clicks.clone();
        TabBar::new("tabs")
            .w(px(240.))
            .child(
                Tab::new()
                    .debug_selector(|| "first-tab".into())
                    .disabled(self.disabled)
                    .label("First")
                    .on_click(move |_, _, _| child_clicks.set(child_clicks.get() + 1)),
            )
            .when(self.group_handler, |tabs| {
                tabs.on_click(move |ix, _, _| group_clicks.set(*ix + 1))
            })
    }
}

fn harness(
    cx: &mut TestAppContext,
    group_handler: bool,
    disabled: bool,
) -> (
    &mut gpui::VisualTestContext,
    Rc<Cell<usize>>,
    Rc<Cell<usize>>,
) {
    cx.update(crate::theme::init);
    let child_clicks = Rc::new(Cell::new(0));
    let group_clicks = Rc::new(Cell::new(0));
    let (_, cx) = cx.add_window_view({
        let child_clicks = child_clicks.clone();
        let group_clicks = group_clicks.clone();
        move |_, _| Harness {
            group_handler,
            disabled,
            child_clicks,
            group_clicks,
        }
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (cx, child_clicks, group_clicks)
}

#[gpui::test]
fn group_callback_overrides_child_callback(cx: &mut TestAppContext) {
    let (cx, child_clicks, group_clicks) = harness(cx, true, false);
    let position = cx.debug_bounds("first-tab").unwrap().center();
    cx.simulate_click(position, Modifiers::default());
    assert_eq!(child_clicks.get(), 0);
    assert_eq!(group_clicks.get(), 1);
}

#[gpui::test]
fn child_callback_is_preserved_without_group_callback(cx: &mut TestAppContext) {
    let (cx, child_clicks, group_clicks) = harness(cx, false, false);
    let position = cx.debug_bounds("first-tab").unwrap().center();
    cx.simulate_click(position, Modifiers::default());
    assert_eq!(child_clicks.get(), 1);
    assert_eq!(group_clicks.get(), 0);
}

#[gpui::test]
fn disabled_tab_suppresses_child_and_group_callbacks(cx: &mut TestAppContext) {
    let (cx, child_clicks, group_clicks) = harness(cx, true, true);
    let position = cx.debug_bounds("first-tab").unwrap().center();
    cx.simulate_click(position, Modifiers::default());
    assert_eq!(child_clicks.get(), 0);
    assert_eq!(group_clicks.get(), 0);
}

struct ContentHarness;

impl Render for ContentHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        TabBar::new("content-tabs").w(px(320.)).child(
            Tab::new()
                .prefix(div().debug_selector(|| "tab-prefix".into()).child("P"))
                .child(div().debug_selector(|| "tab-child".into()).child("Content"))
                .suffix(div().debug_selector(|| "tab-suffix".into()).child("S")),
        )
    }
}

#[gpui::test]
fn prefix_content_and_suffix_keep_their_order(cx: &mut TestAppContext) {
    cx.update(crate::theme::init);
    let (_, cx) = cx.add_window_view(|_, _| ContentHarness);
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let prefix = cx.debug_bounds("tab-prefix").unwrap();
    let child = cx.debug_bounds("tab-child").unwrap();
    let suffix = cx.debug_bounds("tab-suffix").unwrap();
    assert!(prefix.origin.x < child.origin.x);
    assert!(child.origin.x < suffix.origin.x);
    assert!(prefix.size.width > px(0.));
    assert!(child.size.width > px(0.));
    assert!(suffix.size.width > px(0.));
}

struct ScrollHarness {
    scroll_handle: ScrollHandle,
}

struct DynamicScrollHarness {
    scroll_handle: ScrollHandle,
    menu: bool,
    size: Size,
    tabs: usize,
    selected_index: usize,
}

struct ManualScrollHarness {
    scroll_handle: ScrollHandle,
    tabs: usize,
    selected_index: usize,
    label: &'static str,
    top: Pixels,
}

impl ScrollHarness {
    fn tabs() -> impl Iterator<Item = Tab> {
        (0..5).map(|ix| {
            Tab::new()
                .w(px(60.))
                .label(format!("Tab {ix}"))
                .debug_selector(move || format!("tab-{ix}"))
        })
    }
}

impl Render for ScrollHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(100.)).child(
            TabBar::new("scrolling-tabs")
                .w_full()
                .segmented()
                .menu(true)
                .track_scroll(&self.scroll_handle)
                .selected_index(4)
                .children(Self::tabs()),
        )
    }
}

impl DynamicScrollHarness {
    fn tabs(&self) -> impl Iterator<Item = Tab> {
        (0..self.tabs).map(|ix| {
            Tab::new()
                .w(px(60.))
                .label(format!("Tab {ix}"))
                .debug_selector(move || format!("dynamic-tab-{ix}"))
        })
    }
}

impl Render for DynamicScrollHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(100.))
            .debug_selector(|| "dynamic-bar".into())
            .child(
                TabBar::new("dynamic-scrolling-tabs")
                    .with_size(self.size)
                    .w_full()
                    .segmented()
                    .menu(self.menu)
                    .track_scroll(&self.scroll_handle)
                    .selected_index(self.selected_index)
                    .children(self.tabs()),
            )
    }
}

impl ManualScrollHarness {
    fn tabs(&self) -> impl Iterator<Item = Tab> {
        let width = if self.label == "old" {
            px(60.)
        } else {
            px(120.)
        };
        let label = self.label;
        (0..self.tabs).map(move |ix| {
            Tab::new()
                .w(width)
                .label(format!("Tab {ix} {label}"))
                .debug_selector(move || format!("manual-tab-{ix}"))
        })
    }
}

impl Render for ManualScrollHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(160.)).h(px(40.)).child(
            div().relative().top(self.top).w_full().child(
                TabBar::new("manual-scrolling-tabs")
                    .w_full()
                    .segmented()
                    .menu(true)
                    .track_scroll(&self.scroll_handle)
                    .selected_index(self.selected_index)
                    .children(self.tabs()),
            ),
        )
    }
}

fn draw(cx: &mut gpui::VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui::test]
fn scrolling_to_a_tab_uses_logical_tab_indices(cx: &mut TestAppContext) {
    cx.update(crate::theme::init);
    let scroll_handle = ScrollHandle::new();
    let (_, cx) = cx.add_window_view({
        let scroll_handle = scroll_handle.clone();
        move |_, _| ScrollHarness { scroll_handle }
    });

    draw(cx);
    draw(cx);
    assert_eq!(scroll_handle.offset().x, px(0.));
    scroll_handle.scroll_to_item(4);
    draw(cx);
    draw(cx);

    let viewport = scroll_handle.bounds();
    let last_tab = cx.debug_bounds("tab-4").unwrap();
    assert!(
        last_tab.left() >= viewport.left(),
        "last tab {last_tab:?} is left of viewport {viewport:?}, offset {:?}",
        scroll_handle.offset()
    );
    assert!(
        last_tab.right() <= viewport.right(),
        "last tab {last_tab:?} is right of viewport {viewport:?}, offset {:?}",
        scroll_handle.offset()
    );
    assert_eq!(scroll_handle.children_count(), 6);
}

#[gpui::test]
fn scrolling_to_a_new_tab_preserves_the_explicit_target(cx: &mut TestAppContext) {
    cx.update(crate::theme::init);
    let scroll_handle = ScrollHandle::new();
    let (view, cx) = cx.add_window_view({
        let scroll_handle = scroll_handle.clone();
        move |_, _| DynamicScrollHarness {
            scroll_handle,
            menu: true,
            size: Size::default(),
            tabs: 4,
            selected_index: 3,
        }
    });

    draw(cx);
    draw(cx);

    view.update(cx, |view, cx| {
        view.tabs = 5;
        view.selected_index = 4;
        view.scroll_handle.scroll_to_item(4);
        cx.notify();
    });
    draw(cx);

    let viewport = scroll_handle.bounds();
    let last_tab = cx.debug_bounds("dynamic-tab-4").unwrap();
    assert!(last_tab.left() >= viewport.left());
    assert!(last_tab.right() <= viewport.right());
    assert_eq!(scroll_handle.children_count(), 6);
}

#[gpui::test]
fn scrolling_to_a_new_tab_preserves_bar_padding(cx: &mut TestAppContext) {
    cx.update(crate::theme::init);
    for (size, padding) in [
        (Size::XSmall, px(2.)),
        (Size::Small, px(3.)),
        (Size::Medium, px(4.)),
        (Size::Large, px(4.)),
    ] {
        let scroll_handle = ScrollHandle::new();
        let (view, cx) = cx.add_window_view({
            let scroll_handle = scroll_handle.clone();
            move |_, _| DynamicScrollHarness {
                scroll_handle,
                menu: false,
                size,
                tabs: 4,
                selected_index: 0,
            }
        });
        draw(cx);
        draw(cx);
        view.update(cx, |view, cx| {
            view.tabs = 5;
            view.scroll_handle.scroll_to_item(4);
            cx.notify();
        });
        draw(cx);
        draw(cx);
        let bar = cx.debug_bounds("dynamic-bar").unwrap();
        let last_tab = cx.debug_bounds("dynamic-tab-4").unwrap();
        assert_eq!(
            bar.right() - last_tab.right(),
            padding,
            "right padding for {size:?}"
        );
        scroll_handle.scroll_to_item(0);
        draw(cx);
        draw(cx);
        let first_tab = cx.debug_bounds("dynamic-tab-0").unwrap();
        assert_eq!(
            first_tab.left() - bar.left(),
            padding,
            "left padding for {size:?}"
        );
        assert_eq!(scroll_handle.children_count(), 5);
    }
}

#[gpui::test]
fn closing_an_unselected_trailing_tab_preserves_manual_scrolling(cx: &mut TestAppContext) {
    cx.update(crate::theme::init);
    let scroll_handle = ScrollHandle::new();
    let (view, cx) = cx.add_window_view({
        let scroll_handle = scroll_handle.clone();
        move |_, _| ManualScrollHarness {
            scroll_handle,
            tabs: 6,
            selected_index: 0,
            label: "old",
            top: px(0.),
        }
    });

    draw(cx);
    scroll_handle.set_offset(gpui::point(px(-100.), px(0.)));
    draw(cx);
    assert_eq!(scroll_handle.offset().x, px(-100.));

    view.update(cx, |view, cx| {
        view.tabs = 5;
        cx.notify();
    });
    draw(cx);

    assert_eq!(scroll_handle.offset().x, px(-100.));
}

#[gpui::test]
fn changing_selection_does_not_move_manual_scrolling(cx: &mut TestAppContext) {
    cx.update(crate::theme::init);
    let scroll_handle = ScrollHandle::new();
    let (view, cx) = cx.add_window_view({
        let scroll_handle = scroll_handle.clone();
        move |_, _| ManualScrollHarness {
            scroll_handle,
            tabs: 6,
            selected_index: 0,
            label: "old",
            top: px(0.),
        }
    });

    draw(cx);
    scroll_handle.set_offset(gpui::point(px(-100.), px(0.)));
    draw(cx);

    view.update(cx, |view, cx| {
        view.selected_index = 5;
        cx.notify();
    });
    draw(cx);

    assert_eq!(scroll_handle.offset().x, px(-100.));
}

#[gpui::test]
fn changing_tab_labels_does_not_move_manual_scrolling(cx: &mut TestAppContext) {
    cx.update(crate::theme::init);
    let scroll_handle = ScrollHandle::new();
    let (view, cx) = cx.add_window_view({
        let scroll_handle = scroll_handle.clone();
        move |_, _| ManualScrollHarness {
            scroll_handle,
            tabs: 6,
            selected_index: 0,
            label: "old",
            top: px(0.),
        }
    });

    draw(cx);
    scroll_handle.set_offset(gpui::point(px(-100.), px(0.)));
    draw(cx);

    view.update(cx, |view, cx| {
        view.label = "new";
        cx.notify();
    });
    draw(cx);

    assert_eq!(scroll_handle.offset().x, px(-100.));
}

#[gpui::test]
fn moving_the_tab_bar_preserves_manual_scrolling(cx: &mut TestAppContext) {
    cx.update(crate::theme::init);
    let scroll_handle = ScrollHandle::new();
    let (view, cx) = cx.add_window_view({
        let scroll_handle = scroll_handle.clone();
        move |_, _| ManualScrollHarness {
            scroll_handle,
            tabs: 6,
            selected_index: 0,
            label: "old",
            top: px(0.),
        }
    });

    draw(cx);
    scroll_handle.set_offset(gpui::point(px(-100.), px(0.)));
    draw(cx);
    assert_eq!(scroll_handle.offset().x, px(-100.));
    let viewport_size = scroll_handle.bounds().size;

    view.update(cx, |view, cx| {
        view.top = px(20.);
        cx.notify();
    });
    draw(cx);

    assert_eq!(scroll_handle.bounds().size, viewport_size);
    assert_eq!(scroll_handle.offset().x, px(-100.));
}

struct FlexHarness {
    variant: TabVariant,
}

impl Render for FlexHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(200.))
            .debug_selector(|| "flex-bar".into())
            .child(
                TabBar::new("flex-tabs")
                    .w_full()
                    .with_variant(self.variant)
                    .selected_index(0)
                    .child(
                        Tab::new()
                            .flex_1()
                            .label("A")
                            .debug_selector(|| "flex-tab-0".into()),
                    )
                    .child(
                        Tab::new()
                            .flex_1()
                            .label("B")
                            .debug_selector(|| "flex-tab-1".into()),
                    ),
            )
    }
}

#[gpui::test]
fn flex_tabs_share_the_available_width(cx: &mut TestAppContext) {
    cx.update(crate::theme::init);
    for variant in [
        TabVariant::Tab,
        TabVariant::Outline,
        TabVariant::Segmented,
        TabVariant::Pill,
        TabVariant::Underline,
    ] {
        let (_, cx) = cx.add_window_view(move |_, _| FlexHarness { variant });
        draw(cx);
        draw(cx);

        let bar = cx.debug_bounds("flex-bar").unwrap();
        let first = cx.debug_bounds("flex-tab-0").unwrap();
        let second = cx.debug_bounds("flex-tab-1").unwrap();
        assert_eq!(first.size.width, second.size.width, "{variant:?}");
        // Only the bar's own padding may remain on either side.
        assert_eq!(
            first.left() - bar.left(),
            bar.right() - second.right(),
            "{variant:?}"
        );
        assert!(
            bar.right() - second.right() <= px(4.),
            "{variant:?}: tabs end at {:?} but the bar ends at {:?}",
            second.right(),
            bar.right()
        );
    }
}
