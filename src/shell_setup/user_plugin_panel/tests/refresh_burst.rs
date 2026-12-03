use std::{io::Write as _, time::Duration};

use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, TestAppContext,
    Window, WindowHandle, div, test::TestWindowExt as _,
};
use nocterm_plugin_api::{ContributionContext, Kind, LocalId, Refresh, View, Zone};
use nocterm_plugin_host::{
    Call, HostPorts, PluginHost,
    test_support::{
        MemoryData, MemoryPackages, MemoryRecords, Script, ScriptedRuntime, package_with,
    },
};
use nocterm_plugin_model::PluginId;
use nocterm_plugin_ports::PluginProviders;
use nocterm_plugin_view::FrameKind;
use nocterm_store::SettingsConfig;

use super::{Content, FrameSpec, RefreshDriver};

struct Widgets {
    contents: Vec<Entity<Content>>,
    _driver: Entity<RefreshDriver>,
}

impl Render for Widgets {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for content in &self.contents {
            content.update(cx, |content, cx| content.visible(true, false, cx));
        }
        div().children(
            self.contents
                .iter()
                .map(|content| content.read(cx).view().clone()),
        )
    }
}

fn window(
    script: &Script,
    guests: u8,
    cx: &mut TestAppContext,
) -> (WindowHandle<Widgets>, Entity<PluginHost>) {
    let host = cx.update(|cx| {
        gpui_kit::init(cx);
        let settings = SettingsConfig::in_memory(Default::default()).install(cx);
        nocterm_ui::init(nocterm_ui::DesignTokens::builtin(), settings, cx);
        cx.new(|_| {
            PluginHost::new(HostPorts {
                records: MemoryRecords::new(),
                data: MemoryData::new(),
                packages: MemoryPackages::new(),
                runtime: ScriptedRuntime::new(script),
                net: None,
            })
        })
    });
    let host_in_window = host.clone();
    let window = cx.add_window(move |window, cx| {
        let host = host_in_window;
        let window_id = window.window_handle().window_id();
        let driver = RefreshDriver::new(host.clone(), window_id, cx);
        let contents = (0..guests)
            .map(|index| {
                let name = format!("widget{index}");
                let plugin = host.update(cx, |host, cx| {
                    host.install(package_with(&name, index, &[]), &[], cx)
                        .unwrap()
                });
                Content::new(
                    host.clone(),
                    driver.clone(),
                    Call {
                        window: window_id,
                        plugin,
                        local: LocalId::parse("face").unwrap(),
                        context: ContributionContext {
                            kind: Kind::Widget,
                            zone: Zone::Right,
                        },
                        in_focus: false,
                        terminal: None,
                    },
                    FrameSpec {
                        name: &name,
                        kind: FrameKind::Bar,
                        dev: false,
                    },
                    PluginProviders::new(),
                    cx,
                )
            })
            .collect();
        Widgets {
            contents,
            _driver: driver,
        }
    });
    (window, host)
}

fn start_refresh_burst(
    guests: u8,
    cx: &mut TestAppContext,
) -> (WindowHandle<Widgets>, Script, usize) {
    let script = Script::new();
    script.render_with(Ok(View {
        refresh: Some(Refresh::NextMinute),
        ..View::default()
    }));
    let (window, host) = window(&script, guests, cx);
    cx.update_window(*window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    cx.run_until_parked();
    for _ in 0..guests {
        advance(cx);
    }
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let before = script.snapshots().len();
    assert!(before >= usize::from(guests) * 2);

    host.update(cx, |host, cx| {
        host.set_placeable(&PluginId::new("user-acme-widget0"), true, cx)
            .unwrap();
    });
    cx.run_until_parked();
    (window, script, before)
}

fn advance(cx: &mut TestAppContext) {
    cx.executor().advance_clock(Duration::from_millis(10));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_refresh_burst_leaves_work_for_a_later_turn(cx: &mut TestAppContext) {
    let (_window, script, before) = start_refresh_burst(3, cx);
    assert_eq!(script.snapshots().len() - before, 2);

    advance(cx);
    assert_eq!(script.snapshots().len() - before, 3);
}

#[gpui_kit::test]
fn closing_the_window_cancels_the_rest_of_the_refresh_burst(cx: &mut TestAppContext) {
    let (window, script, before) = start_refresh_burst(3, cx);
    assert_eq!(script.snapshots().len() - before, 2);
    cx.update_window(*window, |_, window, _| window.remove_window())
        .unwrap();
    advance(cx);
    assert_eq!(script.snapshots().len() - before, 2);
}

#[gpui_kit::test]
#[ignore = "manual work-per-turn profile for 16 simultaneously due widgets"]
fn measure_guest_refreshes_per_foreground_turn(cx: &mut TestAppContext) {
    let (_window, script, before) = start_refresh_burst(16, cx);
    let mut previous = before;
    let mut passes = Vec::new();
    loop {
        let total = script.snapshots().len();
        let processed = total - previous;
        assert!(
            (1..=2).contains(&processed),
            "calls in one turn: {processed}"
        );
        passes.push(processed);
        if total - before >= 16 {
            assert_eq!(total - before, 16);
            break;
        }
        previous = total;
        cx.executor().advance_clock(Duration::from_millis(1));
        cx.run_until_parked();
    }
    writeln!(
        std::io::stdout().lock(),
        "guest refreshes per turn: {passes:?}"
    )
    .unwrap();
}
