use gpui_kit::{AppContext as _, Entity, TestAppContext, WindowOptions, test::TestWindowExt as _};
use nocterm_keymap::KeymapHandle;
use nocterm_settings::SettingsDocument;
use nocterm_store::SettingsConfig;

use crate::KeymapView;

/// Commands declared for the tests only; kept in a module so the actions reference, which
/// reads top-level declarations, does not list them.
mod declared {
    gpui_kit::actions!(workspace, [KeyBindable]);

    /// A command only a menu sends: it cannot be built from a keymap entry.
    #[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
    #[action(namespace = workspace, no_json)]
    pub(super) struct MenuOnly;
}

const DEFAULTS: &str = r#"
[[section]]
context = "Workspace"
[section.bindings]
"ctrl-e" = "workspace::ToggleSidebar"
"#;

fn setup(cx: &mut TestAppContext) -> (gpui_kit::AnyWindowHandle, Entity<KeymapView>, KeymapHandle) {
    setup_with_defaults(DEFAULTS, cx)
}

fn setup_with_defaults(
    defaults: &str,
    cx: &mut TestAppContext,
) -> (gpui_kit::AnyWindowHandle, Entity<KeymapView>, KeymapHandle) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        nocterm_ui::init(
            nocterm_ui::DesignTokens::builtin(),
            (SettingsConfig::in_memory(SettingsDocument::default())).install(cx),
            cx,
        );
        let keymap = KeymapHandle::install(defaults, None, cx);
        let (window, view) = gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| KeymapView::new(keymap.clone(), window, cx))
        })
        .unwrap();
        (window, view, keymap)
    })
}

fn bound(keymap: &KeymapHandle, cx: &mut TestAppContext, keys: &str) -> Vec<String> {
    cx.update(|cx| {
        keymap
            .bindings(cx)
            .into_iter()
            .filter(|binding| binding.keystrokes == keys)
            .map(|binding| binding.action)
            .collect()
    })
}

#[gpui_kit::test]
fn pressing_keys_on_a_shortcut_rebinds_it_and_reset_restores_it(cx: &mut TestAppContext) {
    let (handle, _view, keymap) = setup(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("keymap-search", cx);
        window.input("toggle sidebar", cx);
        window.render_frame(cx);
        assert!(
            window.try_find(("keymap-row", 1usize)).is_none(),
            "one match"
        );
        window.click(("keymap-keys", 0usize), cx);
        // The page takes the next keystroke, even one bound to a command.
        window.press("alt-s", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert!(bound(&keymap, cx, "ctrl-e").is_empty());
    assert_eq!(bound(&keymap, cx, "alt-s"), ["workspace::ToggleSidebar"]);
    cx.update_window(handle, |_, window, cx| {
        window.click(("keymap-reset", 0usize), cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(bound(&keymap, cx, "ctrl-e"), ["workspace::ToggleSidebar"]);
    assert!(bound(&keymap, cx, "alt-s").is_empty());
}

#[gpui_kit::test]
fn escape_cancels_recording_and_find_by_keys_fills_the_search(cx: &mut TestAppContext) {
    let (handle, _view, keymap) = setup(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("keymap-search-keys", cx);
        window.press("ctrl-e", cx);
        window.render_frame(cx);
        assert!(window.try_find(("keymap-row", 0usize)).is_some());
        assert!(window.try_find(("keymap-row", 1usize)).is_none());
        window.click(("keymap-keys", 0usize), cx);
        window.press("escape", cx);
        window.press("alt-s", cx);
    })
    .unwrap();
    assert_eq!(bound(&keymap, cx, "ctrl-e"), ["workspace::ToggleSidebar"]);
    assert!(bound(&keymap, cx, "alt-s").is_empty());
}

fn shared_page(
    keymap: &KeymapHandle,
    cx: &mut TestAppContext,
) -> (gpui_kit::AnyWindowHandle, Entity<KeymapView>) {
    cx.update(|cx| {
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| KeymapView::new(keymap.clone(), window, cx))
        })
        .unwrap()
    })
}
fn search_swap(handle: gpui_kit::AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("keymap-search", cx);
        window.input("toggle sidebar", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
}
fn close_page(
    handle: gpui_kit::AnyWindowHandle,
    view: Entity<KeymapView>,
    cx: &mut TestAppContext,
) {
    let weak = view.downgrade();
    cx.update_window(handle, |_, window, _| window.remove_window())
        .unwrap();
    drop(view);
    cx.run_until_parked();
    assert!(
        weak.upgrade().is_none(),
        "shared observer/interceptor must not retain closed page"
    );
}
#[gpui_kit::test]
fn shared_pages_refresh_survive_window_closure_and_release_recording(cx: &mut TestAppContext) {
    use std::{cell::Cell, rc::Rc};
    let (first, first_view, keymap) = setup(cx);
    let (second, second_view) = shared_page(&keymap, cx);
    search_swap(first, cx);
    search_swap(second, cx);
    let changes = Rc::new(Cell::new(0));
    let seen = changes.clone();
    let _observed = cx.update(|cx| cx.observe(&second_view, move |_, _| seen.set(seen.get() + 1)));
    cx.update_window(first, |_, window, cx| {
        window.click(("keymap-keys", 0usize), cx);
        window.press("alt-s", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(
        changes.get() > 0,
        "other page receives owner notification without local input"
    );
    cx.update_window(second, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("keymap-reset", 0usize)).is_some());
    })
    .unwrap();
    close_page(first, first_view, cx);
    cx.update_window(second, |_, window, cx| {
        window.click(("keymap-reset", 0usize), cx);
        window.render_frame(cx);
        assert!(window.try_find(("keymap-reset", 0usize)).is_none());
        window.click(("keymap-keys", 0usize), cx);
        window.press("alt-t", cx);
    })
    .unwrap();
    cx.run_until_parked();
    let (third, third_view) = shared_page(&keymap, cx);
    search_swap(third, cx);
    cx.update_window(third, |_, window, cx| {
        assert!(window.try_find(("keymap-reset", 0usize)).is_some());
        window.click(("keymap-keys", 0usize), cx);
    })
    .unwrap();
    close_page(second, second_view, cx);
    close_page(third, third_view, cx);
    assert_eq!(bound(&keymap, cx, "alt-t"), ["workspace::ToggleSidebar"]);
}

#[gpui_kit::test]
fn commands_a_keymap_entry_cannot_build_are_not_offered_for_binding(cx: &mut TestAppContext) {
    let (_handle, _view, keymap) = setup(cx);
    let actions: Vec<String> = cx.update(|cx| {
        crate::rows::rows(&keymap, cx)
            .into_iter()
            .map(|row| row.action)
            .collect()
    });
    assert!(actions.contains(&"workspace::KeyBindable".to_owned()));
    assert!(!actions.contains(&"workspace::MenuOnly".to_owned()));
}

fn expanded_keymap() -> String {
    use std::fmt::Write as _;

    let mut defaults = DEFAULTS.to_owned();
    for first in 'a'..='j' {
        for last in 'a'..='z' {
            writeln!(
                defaults,
                "\"ctrl-alt-f11 {first} {last}\" = \"workspace::ToggleSidebar\""
            )
            .unwrap();
        }
    }
    defaults
}

#[gpui_kit::test]
fn scrolling_leaves_search_reachable_and_a_filtered_shortcut_can_be_rebound(
    cx: &mut TestAppContext,
) {
    use gpui_kit::{ScrollDelta, point, px};

    let (handle, _, keymap) = setup_with_defaults(&expanded_keymap(), cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let search_bounds = window.find("keymap-search").bounds();
        assert!(window.try_find(("keymap-row", 0usize)).is_some());
        for _ in 0..10 {
            window.scroll(
                "keymap-results",
                ScrollDelta::Pixels(point(px(0.), px(-120.))),
                cx,
            );
        }
        assert!(window.try_find(("keymap-row", 0usize)).is_none());
        assert_eq!(window.find("keymap-search").bounds(), search_bounds);

        window.click("keymap-search", cx);
        window.input("ctrl-alt-f11 j z", cx);
        window.render_frame(cx);
        assert!(window.try_find(("keymap-row", 1usize)).is_none());
        window.click(("keymap-keys", 0usize), cx);
        window.press("alt-s", cx);
        window.render_frame(cx);
        assert!(window.try_find(("keymap-row", 0usize)).is_none());
    })
    .unwrap();
    assert_eq!(bound(&keymap, cx, "alt-s"), ["workspace::ToggleSidebar"]);
    assert!(bound(&keymap, cx, "ctrl-alt-f11 j z").is_empty());
}

#[gpui_kit::test]
#[ignore = "expanded keymap rendering performance fixture; run in isolation"]
fn measure_expanded_keymap_filtering(cx: &mut TestAppContext) {
    use std::{io::Write as _, time::Instant};

    let defaults = expanded_keymap();
    for _ in 0..3 {
        let (handle, _, _) = setup_with_defaults(&defaults, cx);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("keymap-search", cx);
        })
        .unwrap();
        let start = Instant::now();
        for letter in "toggle sidebar".chars() {
            cx.simulate_input(handle, letter.encode_utf8(&mut [0; 4]));
            cx.update_window(handle, |_, window, cx| window.render_frame(cx))
                .unwrap();
        }
        let elapsed = start.elapsed();
        cx.update_window(handle, |_, window, cx| {
            // The broad query still shows editable shortcut rows.
            assert!(window.try_find(("keymap-keys", 0usize)).is_some());
            window.press("ctrl-a", cx);
            window.input("ctrl-alt-f11 j z", cx);
            window.render_frame(cx);
            assert!(window.try_find(("keymap-keys", 0usize)).is_some());
            assert!(window.try_find(("keymap-keys", 1usize)).is_none());
        })
        .unwrap();
        writeln!(
            std::io::stdout().lock(),
            "260 shortcuts, 14 edits: {elapsed:.2?}"
        )
        .unwrap();
    }
}
