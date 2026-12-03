// Nocterm modifications, licensed under the upstream Apache-2.0 license.
use super::ListState;
use crate::{
    IndexPath,
    list::{ListDelegate, ListItem},
};
use gpui::{
    App, Context, Focusable as _, Task, TestAppContext, VisualTestContext, Window, WindowHandle,
    px, size,
};
use instant::Duration;

struct Searches;

impl ListDelegate for Searches {
    type Item = ListItem;

    fn perform_search(
        &mut self,
        query: &str,
        window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Task<()> {
        if query == "pending" {
            let delay = cx.background_executor().timer(Duration::from_secs(1));
            return cx.spawn_in(window, async move |_, _| delay.await);
        }
        Task::ready(())
    }

    fn set_selected_index(
        &mut self,
        _: Option<IndexPath>,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) {
    }

    fn items_count(&self, _: usize, _: &App) -> usize {
        1
    }

    fn render_item(
        &mut self,
        index: IndexPath,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) -> Option<ListItem> {
        Some(ListItem::new(index.row))
    }
}

fn setup(cx: &mut TestAppContext) -> WindowHandle<ListState<Searches>> {
    cx.update(crate::init);
    cx.open_window(size(px(320.), px(220.)), |window, cx| {
        ListState::new(Searches, window, cx).searchable(true)
    })
}

fn search(window: WindowHandle<ListState<Searches>>, query: &str, cx: &mut TestAppContext) {
    window
        .update(cx, |list, window, cx| list.set_query(query, window, cx))
        .unwrap();
    cx.run_until_parked();
}

fn spinner_visible(window: WindowHandle<ListState<Searches>>, cx: &TestAppContext) -> bool {
    VisualTestContext::from_window(window.into(), cx)
        .debug_bounds("spinner")
        .is_some()
}

#[gpui::test]
fn ready_list_search_has_no_loading_animation(cx: &mut TestAppContext) {
    let window = setup(cx);

    search(window, "ready", cx);
    assert!(!spinner_visible(window, cx));
}

#[gpui::test]
fn pending_list_search_shows_loading_until_completion(cx: &mut TestAppContext) {
    let window = setup(cx);

    search(window, "pending", cx);
    assert!(spinner_visible(window, cx));
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    assert!(!spinner_visible(window, cx));
}

#[gpui::test]
fn ready_list_search_replaces_a_pending_search_without_loading(cx: &mut TestAppContext) {
    let window = setup(cx);

    search(window, "pending", cx);
    assert!(spinner_visible(window, cx));
    search(window, "ready", cx);
    assert!(!spinner_visible(window, cx));
}

#[gpui::test]
fn retyping_an_earlier_query_replaces_the_pending_search(cx: &mut TestAppContext) {
    let window = setup(cx);
    search(window, "ready", cx);
    search(window, "pending", cx);
    assert!(spinner_visible(window, cx));
    window
        .update(cx, |list, window, cx| {
            window.focus(&list.focus_handle(cx), cx)
        })
        .unwrap();

    let mut visual = VisualTestContext::from_window(window.into(), cx);
    visual.dispatch_action(gpui_base::input::SelectAll);
    visual.simulate_input("ready");

    assert!(!spinner_visible(window, cx));
}
