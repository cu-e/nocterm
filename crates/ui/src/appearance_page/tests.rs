//! Appearance behavior through rendered controls and explicit shared ports.
use super::AppearanceSettingsPage;
use crate::{AppearanceSettings, ThemeUi};
use gpui_kit::{
    AppContext as _, Entity, Pixels, ScrollDelta, ScrollHandle, TestAppContext, WindowOptions, div,
    point,
    prelude::*,
    px,
    test::{TestSupportExt as _, TestWindowExt as _},
};
use nocterm_themes::{Appearance, ExtensionInfo, ThemeLibrary, test_support::InMemoryThemes};
use std::sync::Arc;
fn info(id: &str) -> ExtensionInfo {
    serde_json::from_str(&format!(r#"{{"id":"{id}","name":"{id}","version":"1"}}"#)).unwrap()
}
fn backend() -> Arc<InMemoryThemes> {
    let backend = Arc::new(InMemoryThemes::default());
    let document=br##"{"themes":[{"name":"Fake Dark","appearance":"dark","style":{"background":"#123"}},{"name":"Fake Light","appearance":"light","style":{"background":"#eee"}}]}"##;
    for id in ["fake", "failure"] {
        backend.offer(info(id), document.to_vec());
    }
    backend.fail_install("failure", true);
    backend
}
fn setup(
    cx: &mut TestAppContext,
    backend: Arc<InMemoryThemes>,
) -> (
    gpui_kit::AnyWindowHandle,
    Entity<AppearanceSettingsPage>,
    ThemeUi,
) {
    setup_scroll(cx, backend, px(2000.), ScrollHandle::new())
}

struct AppearanceScroll {
    view: Entity<AppearanceSettingsPage>,
    scroll: ScrollHandle,
}

impl gpui_kit::Render for AppearanceScroll {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        div()
            .id("appearance-scroll")
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(self.view.clone())
    }
}

fn setup_scroll(
    cx: &mut TestAppContext,
    backend: Arc<InMemoryThemes>,
    height: Pixels,
    scroll: ScrollHandle,
) -> (
    gpui_kit::AnyWindowHandle,
    Entity<AppearanceSettingsPage>,
    ThemeUi,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        let ready = crate::init(
            crate::DesignTokens::builtin(),
            (nocterm_store::SettingsConfig::in_memory(
                nocterm_settings::SettingsDocument::default(),
            ))
            .install(cx),
            cx,
        );
        let service = nocterm_theme_service::ThemesHandle::install(
            Some(backend.clone()),
            Some(backend.clone()),
            backend.scan(),
            cx,
        );
        let themes = ThemeUi::install(
            ready.settings().clone(),
            service,
            crate::DesignTokens::builtin(),
            cx,
        );
        let supplied = themes.clone();
        let (handle, view) = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(gpui_kit::WindowBounds::Windowed(gpui_kit::Bounds::new(
                    gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)),
                    gpui_kit::size(gpui_kit::px(1100.), height),
                ))),
                ..WindowOptions::default()
            },
            cx,
            |window, cx| {
                let view = cx.new(|cx| {
                    AppearanceSettingsPage::new(
                        supplied,
                        crate::SettingsPageContext::new(
                            ready.settings().clone(),
                            crate::SettingsPageFeedback::new(cx),
                        ),
                        window,
                        cx,
                    )
                });
                cx.new(|_| AppearanceScroll { view, scroll })
            },
        )
        .unwrap();
        (handle, view.read(cx).view.clone(), themes)
    })
}
fn click(handle: gpui_kit::AnyWindowHandle, id: &'static str, cx: &mut TestAppContext) {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    })
    .unwrap();
    cx.run_until_parked();
}
#[gpui_kit::test]
fn opening_is_offline_and_browse_requires_an_explicit_action(cx: &mut TestAppContext) {
    let backend = backend();
    let (handle, _, _) = setup(cx, backend.clone());
    cx.run_until_parked();
    assert_eq!(backend.searches(), 0);
    assert_eq!(backend.installs(), 0);
    click(handle, "browse-zed-themes", cx);
    assert_eq!(backend.searches(), 1);
    assert_eq!(backend.installs(), 0);
    click(handle, "install-theme-fake", cx);
    assert_eq!(backend.installs(), 1);
}

#[gpui_kit::test]
fn repeated_browse_while_the_registry_is_blocked_coalesces_one_latest_request(
    cx: &mut TestAppContext,
) {
    let backend = backend();
    let (started, receiving) = std::sync::mpsc::channel();
    let gate = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
    let blocked = gate.clone();
    backend.before_search(Some(Arc::new(move || {
        started.send(()).unwrap();
        let (state, changed) = blocked.as_ref();
        let mut open = state.lock().unwrap();
        while !*open {
            open = changed.wait(open).unwrap();
        }
    })));
    let (handle, _, _) = setup(cx, backend.clone());
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("browse-zed-themes", cx);
    })
    .unwrap();
    let dispatcher = cx.executor().dispatcher().clone();
    let worker = std::thread::spawn(move || assert!(dispatcher.as_test().unwrap().tick(true)));
    receiving
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    for _ in 0..3 {
        // Dispatch real controls while native work is held, without polling the foreground
        // waiter on a deterministic scheduler from a different physical thread.
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("browse-zed-themes", cx);
        })
        .unwrap();
    }
    let before_release = backend.searches();
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    worker.join().unwrap();
    cx.run_until_parked();
    assert_eq!(before_release, 1);
    assert_eq!(backend.searches(), 2);
}
#[gpui_kit::test]
async fn uninstall_rebases_current_selection_and_retains_surviving_duplicates(
    cx: &mut TestAppContext,
) {
    let backend = backend();
    backend.install(&info("fake")).unwrap();
    backend.offer(
        info("other"),
        br#"{"themes":[{"name":"Fake Dark","appearance":"dark","style":{}}]}"#.to_vec(),
    );
    backend.install(&info("other")).unwrap();
    let (handle, _, themes) = setup(cx, backend);
    cx.update(|cx| {
        themes.settings().update::<AppearanceSettings>(cx, |s| {
            s.dark_theme = Some("Fake Dark".into());
            s.light_theme = Some("Fake Light".into());
        })
    })
    .await
    .unwrap();
    click(handle, "uninstall-theme-fake", cx);
    cx.update(|cx| {
        let settings = themes.settings().setting::<AppearanceSettings>(cx);
        assert_eq!(settings.dark_theme.as_deref(), Some("Fake Dark"));
        assert_eq!(settings.light_theme, None);
        assert!(
            themes
                .themes()
                .catalog(cx)
                .find("Fake Dark", Appearance::Dark)
                .is_some()
        );
    });
}
#[gpui_kit::test]
fn shared_status_and_admitted_install_survive_the_originating_page(cx: &mut TestAppContext) {
    let backend = backend();
    let (handle, view, themes) = setup(cx, backend.clone());
    let task = cx.update(|cx| themes.themes().install_pack(info("fake"), cx));
    cx.update(|cx| assert!(themes.themes().busy("fake", cx)));
    drop(task);
    drop(view);
    cx.update_window(handle, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        assert!(!themes.themes().busy("fake", cx));
        assert!(
            themes
                .themes()
                .catalog(cx)
                .find("Fake Dark", Appearance::Dark)
                .is_some()
        );
    });
    assert_eq!(backend.installs(), 1);
}

fn user_files(backend: &InMemoryThemes, start: usize, end: usize) {
    for index in start..end {
        let path = if index.is_multiple_of(5) {
            format!("Theme-{index:04} {}.json", "界 ".repeat(58))
        } else {
            format!("Theme-{index:04}.json")
        };
        let bytes = serde_json::to_vec(&serde_json::json!({
            "themes": [{
                "name": format!("User Theme {index:04}"),
                "appearance": "dark",
                "style": { "background": "#234" }
            }]
        }))
        .unwrap();
        backend.user_document(path.into(), bytes);
    }
}

fn search_dark_themes(handle: gpui_kit::AnyWindowHandle, query: &str, cx: &mut TestAppContext) {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.within("dark-theme-picker").click("input", cx);
        window.input(query, cx);
    })
    .unwrap();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(250));
    cx.run_until_parked();
}

fn confirm_dark_theme(
    handle: gpui_kit::AnyWindowHandle,
    themes: &ThemeUi,
    expected: &str,
    cx: &mut TestAppContext,
) {
    cx.update_window(handle, |_, window, cx| window.press("enter", cx))
        .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(
            themes
                .settings()
                .setting::<AppearanceSettings>(cx)
                .dark_theme
                .as_deref(),
            Some(expected)
        );
    });
}

#[gpui_kit::test]
fn searching_the_dark_picker_commits_the_filtered_theme(cx: &mut TestAppContext) {
    let backend = backend();
    user_files(&backend, 0, 32);
    let (handle, _, themes) = setup(cx, backend);
    search_dark_themes(handle, "User Theme 0017", cx);
    confirm_dark_theme(handle, &themes, "User Theme 0017", cx);
}

#[gpui_kit::test]
async fn another_settings_section_does_not_clear_the_theme_search(cx: &mut TestAppContext) {
    let backend = backend();
    user_files(&backend, 0, 32);
    let (handle, _, themes) = setup(cx, backend);
    search_dark_themes(handle, "User Theme 0017", cx);
    cx.update(|cx| {
        themes
            .settings()
            .update::<crate::TerminalSettings>(cx, |settings| {
                settings.copy_on_select = !settings.copy_on_select;
            })
    })
    .await
    .unwrap();
    cx.run_until_parked();
    confirm_dark_theme(handle, &themes, "User Theme 0017", cx);
}

#[gpui_kit::test]
async fn changing_the_light_theme_preserves_the_dark_theme_search(cx: &mut TestAppContext) {
    let backend = backend();
    backend.install(&info("fake")).unwrap();
    user_files(&backend, 0, 32);
    let (handle, _, themes) = setup(cx, backend);
    search_dark_themes(handle, "User Theme 0017", cx);
    cx.update(|cx| {
        themes
            .settings()
            .update::<AppearanceSettings>(cx, |settings| {
                settings.light_theme = Some("Fake Light".into());
            })
    })
    .await
    .unwrap();
    cx.run_until_parked();
    confirm_dark_theme(handle, &themes, "User Theme 0017", cx);
}

#[gpui_kit::test]
async fn a_failed_theme_install_preserves_an_active_search(cx: &mut TestAppContext) {
    let backend = backend();
    user_files(&backend, 0, 32);
    let (handle, _, themes) = setup(cx, backend);
    search_dark_themes(handle, "User Theme 0017", cx);
    assert!(
        cx.update(|cx| themes.themes().install_pack(info("failure"), cx))
            .await
            .is_err()
    );
    cx.run_until_parked();
    confirm_dark_theme(handle, &themes, "User Theme 0017", cx);
}

#[gpui_kit::test]
fn a_reloaded_catalog_offers_the_newly_discovered_theme(cx: &mut TestAppContext) {
    let backend = backend();
    user_files(&backend, 0, 32);
    let (handle, _, themes) = setup(cx, backend.clone());
    user_files(&backend, 32, 50);
    cx.update(|cx| themes.themes().reload(cx));
    cx.run_until_parked();
    search_dark_themes(handle, "User Theme 0049", cx);
    confirm_dark_theme(handle, &themes, "User Theme 0049", cx);
}

#[gpui_kit::test]
#[ignore = "release measurement of Appearance reacting to settings publications"]
async fn measure_appearance_picker_settings_publications(cx: &mut TestAppContext) {
    use std::{io::Write as _, time::Instant};

    for count in [32, 1_800] {
        let backend = backend();
        user_files(&backend, 0, count);
        let (handle, _, themes) = setup(cx, backend);
        cx.update_window(handle, |_, window, cx| window.render_frame(cx))
            .unwrap();
        cx.run_until_parked();
        let mut samples = [std::time::Duration::ZERO; 256];
        for sample in &mut samples {
            let start = Instant::now();
            cx.update(|cx| {
                themes
                    .settings()
                    .update::<crate::TerminalSettings>(cx, |settings| {
                        settings.copy_on_select = !settings.copy_on_select;
                    })
            })
            .await
            .unwrap();
            *sample = start.elapsed();
        }
        samples.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "themes={count} publications={} median={:?} p95={:?}",
            samples.len(),
            samples[samples.len() / 2],
            samples[samples.len() * 95 / 100]
        )
        .unwrap();
    }
}

#[gpui_kit::test]
fn browser_stays_reachable_through_the_same_scroll_after_theme_reload(cx: &mut TestAppContext) {
    let backend = backend();
    user_files(&backend, 0, 48);
    let scroll = ScrollHandle::new();
    let (handle, _, themes) = setup_scroll(cx, backend.clone(), px(700.), scroll.clone());
    let initial_extent = cx
        .update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(!window.find("browse-zed-themes").visible());
            scroll.max_offset().y
        })
        .unwrap();
    assert!(initial_extent > px(1000.));

    user_files(&backend, 48, 96);
    cx.update(|cx| themes.themes().reload(cx));
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(scroll.max_offset().y > initial_extent + px(1000.));
        scroll.scroll_to_bottom();
        window.render_frame(cx);
        assert!(window.find("browse-zed-themes").visible());
        window.click("browse-zed-themes", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(backend.searches(), 1);
}

#[gpui_kit::test]
#[ignore = "release measurement of the Appearance file list with real GPUI scroll events"]
fn measure_appearance_scroll_with_large_theme_catalog(cx: &mut TestAppContext) {
    use std::{io::Write as _, time::Instant};
    for count in [32, 1_800] {
        let backend = backend();
        user_files(&backend, 0, count);
        let scroll = ScrollHandle::new();
        let (handle, _, _) = setup_scroll(cx, backend, px(700.), scroll.clone());
        let opening = cx
            .update_window(handle, |_, window, cx| {
                let start = Instant::now();
                window.render_frame(cx);
                start.elapsed()
            })
            .unwrap();
        let scrolling = cx
            .update_window(handle, |_, window, cx| {
                let start = Instant::now();
                for _ in 0..32 {
                    window.scroll(
                        "appearance-scroll",
                        ScrollDelta::Pixels(point(px(0.), px(-32.))),
                        cx,
                    );
                    window.render_frame(cx);
                }
                start.elapsed()
            })
            .unwrap();
        assert!(scroll.offset().y < px(-600.));
        writeln!(
            std::io::stdout().lock(),
            "files={count} opening={opening:?} scroll_32={scrolling:?}"
        )
        .unwrap();
    }
}

struct ThemeFileRows {
    virtual_rows: Option<super::user_files::UserFiles>,
    labels: Arc<[gpui_kit::SharedString]>,
    scroll: ScrollHandle,
}

impl gpui_kit::Render for ThemeFileRows {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        let mut rows = vec![crate::form::note("Intro", cx)];
        if let Some(virtual_rows) = &self.virtual_rows {
            rows.extend(virtual_rows.element());
        } else {
            rows.extend(
                self.labels
                    .iter()
                    .map(|label| crate::form::note(label.clone(), cx)),
            );
        }
        rows.push(crate::form::note("After all files", cx));
        div()
            .id("theme-file-test-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(crate::form::section("Installed themes", rows, cx))
    }
}

#[gpui_kit::test]
fn theme_file_rows_keep_the_same_scroll_extent_after_width_and_text_scale_changes(
    cx: &mut TestAppContext,
) {
    let backend = backend();
    user_files(&backend, 0, 96);
    let catalog = Arc::new(backend.scan());
    let labels: Arc<[gpui_kit::SharedString]> = catalog
        .entries()
        .iter()
        .map(|entry| {
            let nocterm_themes::ThemeSource::User(path) = &entry.source else {
                panic!("expected a user file");
            };
            format!("User file: {}", path.file_name().unwrap().to_string_lossy()).into()
        })
        .collect();
    let windows = cx.update(|cx| {
        gpui_kit::init(cx);
        [false, true].map(|virtualized| {
            let scroll = ScrollHandle::new();
            let mut virtual_rows = super::user_files::UserFiles::default();
            virtual_rows.prepare(&catalog);
            let (handle, _) = gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
                cx.new(|_| ThemeFileRows {
                    virtual_rows: virtualized.then_some(virtual_rows),
                    labels: labels.clone(),
                    scroll: scroll.clone(),
                })
            })
            .unwrap();
            (handle, scroll)
        })
    });
    for (scale, width, rem) in [(1., 1000., 16.), (1.25, 480., 16.), (1.3, 720., 20.)] {
        let [eager, visible] = windows.each_ref().map(|(handle, scroll)| {
            cx.simulate_window_scale_factor_change(*handle, scale);
            cx.update_window(*handle, |_, window, _| {
                window.resize(gpui_kit::size(px(width), px(500.)));
                window.set_rem_size(px(rem));
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(*handle, |_, window, cx| {
                window.render_frame(cx);
                scroll.max_offset().y
            })
            .unwrap()
        });
        assert!(
            (eager - visible).abs() < px(1. / scale),
            "scale={scale} width={width} eager={eager:?} visible={visible:?}"
        );
    }
}
