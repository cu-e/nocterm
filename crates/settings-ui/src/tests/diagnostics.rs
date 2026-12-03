use super::*;
use gpui_kit::AnyWindowHandle;
use nocterm_settings::SettingsDocument;
use nocterm_ui::{AppearanceSettings, TerminalSettings};
use std::io::Write as _;

fn hosts(
    count: usize,
    malformed: bool,
    cx: &mut TestAppContext,
) -> (SettingsHandle, Vec<(AnyWindowHandle, Entity<SettingsView>)>) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        let document = if malformed {
            SettingsDocument::from_table(
                "[terminal]\nfont_szie = 1\n[foreign]\nvalue = 1\n"
                    .parse()
                    .unwrap(),
            )
        } else {
            SettingsDocument::default()
        };
        let installed = nocterm_store::SettingsConfig::in_memory(document).install(cx);
        nocterm_ui::init(nocterm_ui::DesignTokens::builtin(), installed.clone(), cx);
        installed.register::<AppearanceSettings>(cx);
        installed.register::<TerminalSettings>(cx);
        let views = (0..count)
            .map(|_| {
                let builtins = ["appearance", "terminal", "local-shell", "ssh", "ai"].map(|id| {
                    SettingsPageSpec::contextual(id, id, |_, _, cx| {
                        cx.new(|cx| EmptyPage {
                            focus: cx.focus_handle(),
                        })
                    })
                });
                gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                    cx.new(|cx| {
                        SettingsView::with_pages(
                            test_catalog(builtins, Vec::new()),
                            installed.clone(),
                            window,
                            cx,
                        )
                    })
                })
                .unwrap()
            })
            .collect();
        (installed, views)
    })
}

#[gpui_kit::test]
#[ignore = "manual release profile of settings host publication and rendering"]
fn measure_settings_host_publications(cx: &mut TestAppContext) {
    let count = std::env::var("NOCTERM_PROFILE_HOSTS")
        .map_or(Ok(16), |count| count.parse::<usize>())
        .unwrap();
    let malformed = std::env::var("NOCTERM_PROFILE_MALFORMED").is_ok_and(|value| value == "1");
    let (settings, hosts) = hosts(count, malformed, cx);
    cx.run_until_parked();
    let notifications = Rc::new(Cell::new(0usize));
    let _observations: Vec<_> = cx.update(|cx| {
        hosts
            .iter()
            .map(|(_, host)| {
                let count = notifications.clone();
                cx.observe(host, move |_, _| count.set(count.get() + 1))
            })
            .collect()
    });
    for mode in ["publication", "frames"] {
        for sample in 0..7 {
            notifications.set(0);
            let start = std::time::Instant::now();
            for i in 0..32 {
                let receipt = cx.update(|cx| {
                    settings.update::<AppearanceSettings>(cx, move |value| {
                        value.detect_server_country = i % 2 == 0;
                    })
                });
                cx.foreground_executor().block_test(receipt).unwrap();
                if mode == "frames" {
                    for (window, _) in &hosts {
                        cx.update_window(*window, |_, window, cx| window.render_frame(cx))
                            .unwrap();
                    }
                }
            }
            writeln!(
                std::io::stdout().lock(),
                "mode={mode} sample={sample} hosts={count} malformed={malformed} notifications={} elapsed_ns={}",
                notifications.get(),
                start.elapsed().as_nanos()
            )
            .unwrap();
        }
    }
    for (_, host) in hosts {
        cx.update(|cx| assert_eq!(host.read(cx).selected_page_id(), "appearance"));
    }
}

#[gpui_kit::test]
fn the_host_refreshes_when_a_broken_section_is_repaired_not_for_unrelated_edits(
    cx: &mut TestAppContext,
) {
    let (settings, hosts) = hosts(1, true, cx);
    let (_, host) = &hosts[0];
    cx.run_until_parked();
    let notifications = Rc::new(Cell::new(0));
    let count = notifications.clone();
    let _observation = cx.update(|cx| cx.observe(host, move |_, _| count.set(count.get() + 1)));
    let publish = cx.update(|cx| {
        settings.update::<AppearanceSettings>(cx, |settings| {
            settings.detect_server_country = false;
        })
    });
    cx.foreground_executor().block_test(publish).unwrap();
    assert_eq!(notifications.get(), 0);
    cx.update(|cx| assert_eq!(settings.section_errors(cx).len(), 2));

    let repair = cx.update(|cx| {
        settings.update::<TerminalSettings>(cx, |settings| {
            settings.font_size = Some(18.);
        })
    });
    cx.foreground_executor().block_test(repair).unwrap();
    cx.run_until_parked();
    assert_eq!(notifications.get(), 1);
    cx.update(|cx| {
        let remaining = settings.section_errors(cx);
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].key, "foreign");
        assert_eq!(host.read(cx).selected_page_id(), "appearance");
    });
}

struct ObservingPage {
    settings: SettingsHandle,
    focus: FocusHandle,
    _follow: Subscription,
}

impl ObservingPage {
    fn new(settings: SettingsHandle, cx: &mut Context<Self>) -> Self {
        let weak = cx.weak_entity();
        let follow = settings.observe_section::<AppearanceSettings>(cx, move |cx| {
            let _ = weak.update(cx, |_, cx| cx.notify());
        });
        Self {
            settings,
            focus: cx.focus_handle(),
            _follow: follow,
        }
    }
}

impl Focusable for ObservingPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ObservingPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = if self
            .settings
            .setting::<AppearanceSettings>(cx)
            .detect_server_country
        {
            "Detection enabled"
        } else {
            "Detection disabled"
        };
        div()
            .id("observed-setting")
            .aria_label(text)
            .test_support()
            .child(text)
    }
}
impl SettingsPage for ObservingPage {}

#[gpui_kit::test]
fn an_independent_page_updates_without_invalidating_the_host(cx: &mut TestAppContext) {
    let (settings, window, host) = cx.update(|cx| {
        let fixture = host_fixture(cx);
        let settings = fixture.installed;
        let page = SettingsPageSpec::contextual("owner", "Owner", |context, _, cx| {
            cx.new(|cx| ObservingPage::new(context.settings().clone(), cx))
        });
        let catalog =
            SettingsCatalog::new(vec![SettingsPageRegistration::eager(page)], "owner").unwrap();
        let (window, host) = gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| SettingsView::with_pages(catalog, settings.clone(), window, cx))
        })
        .unwrap();
        (settings, window, host)
    });
    cx.run_until_parked();
    let count = Rc::new(Cell::new(0));
    let observer = count.clone();
    let _observation =
        cx.update(|cx| cx.observe(&host, move |_, _| observer.set(observer.get() + 1)));
    let label = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.find("observed-setting").label().unwrap().to_owned()
        })
        .unwrap()
    };
    assert_eq!(label(cx), "Detection enabled");
    let changed = cx.update(|cx| {
        settings.update::<AppearanceSettings>(cx, |settings| settings.detect_server_country = false)
    });
    cx.foreground_executor().block_test(changed).unwrap();
    cx.run_until_parked();
    assert_eq!(count.get(), 0);
    assert_eq!(label(cx), "Detection disabled");
}
