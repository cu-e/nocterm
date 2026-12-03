use std::{rc::Rc, sync::Arc, time::Duration};

use gpui_kit::{AppContext as _, TestAppContext, WindowHandle, test::TestWindowExt as _};
use nocterm_plugin_api::{Event, Kind, Refresh, View};
use nocterm_plugin_host::{
    HostPorts, PluginHost,
    test_support::{
        MemoryData, MemoryPackages, MemoryRecords, Script, ScriptedRuntime, package_with,
    },
};
use nocterm_plugin_model::{ContributionId, GroupId, PluginSet};
use nocterm_plugin_ports::PluginProviders;
use nocterm_snippets_ui::plugin::LIBRARY;
use nocterm_store::SettingsConfig;
use nocterm_ui::{LayoutHandle, PluginSetHandle};
use nocterm_window_layout::{Bar, BarItem, GroupEntry, LayoutPreset, LayoutSettings, PresetId};
use nocterm_workspace::{Deps, PanelRegistration, Workspace, test_support::TestPanel};

use super::super::{Badges, RefreshDriver, WindowSync, attach};
use crate::shell_setup::plugin_catalog;

const BOARD: ContributionId = ContributionId::new("user-acme-clock.board");
const CLOCK_FACE: ContributionId = ContributionId::new("user-acme-clock.face");
const OTHER_FACE: ContributionId = ContributionId::new("user-acme-other.face");

fn settings(widget: Option<&ContributionId>) -> SettingsConfig {
    let id = PresetId::new("p1");
    SettingsConfig::in_memory(Default::default()).with(LayoutSettings {
        active: Some(id.clone()),
        presets: vec![LayoutPreset {
            id,
            name: "Plugin panel test".into(),
            bar: Bar {
                left: vec![BarItem::Group {
                    id: GroupId::new("navigation"),
                    name: None,
                    side: None,
                    primary: true,
                    members: vec![
                        GroupEntry::Panel(LIBRARY.id.clone()),
                        GroupEntry::Panel(BOARD.clone()),
                    ],
                }],
                right: widget
                    .map(|id| BarItem::Item { id: id.clone() })
                    .into_iter()
                    .collect(),
                ..Bar::default()
            },
            tray: [CLOCK_FACE, OTHER_FACE]
                .into_iter()
                .filter(|id| Some(id) != widget)
                .collect(),
            open: vec![LIBRARY.id.clone()],
            ..LayoutPreset::default()
        }],
    })
}

fn workspace(
    script: &Script,
    widget: Option<&ContributionId>,
    cx: &mut TestAppContext,
) -> WindowHandle<Workspace> {
    let (host, settings, source) = cx.update(|cx| {
        gpui_kit::init(cx);
        let settings = settings(widget).install(cx);
        nocterm_ui::init(nocterm_ui::DesignTokens::builtin(), settings.clone(), cx);
        let host = cx.new(|_| {
            PluginHost::new(HostPorts {
                records: MemoryRecords::new(),
                data: MemoryData::new(),
                packages: MemoryPackages::new(),
                runtime: ScriptedRuntime::new(script),
                net: None,
            })
        });
        let set = host.update(cx, |host, cx| {
            let id = host
                .install(package_with("clock", 1, &[]), &[], cx)
                .unwrap();
            host.set_placeable(&id, true, cx).unwrap();
            if widget == Some(&OTHER_FACE) {
                let id = host
                    .install(package_with("other", 2, &[]), &[], cx)
                    .unwrap();
                host.set_placeable(&id, true, cx).unwrap();
            }
            PluginSet::system(Arc::new(plugin_catalog().unwrap()))
                .with_users(host.entries(), host.revision())
                .unwrap()
        });
        (host, settings, PluginSetHandle::new(set, cx))
    });
    cx.add_window(move |window, cx| {
        let deps = Deps::new(LayoutHandle::in_memory(cx))
            .with_settings(settings)
            .with_plugin_source(Rc::new(source.clone()));
        let mut workspace = Workspace::new(deps, window, cx);
        workspace
            .register_panel(
                PanelRegistration::new(&LIBRARY, |_, _, cx| {
                    TestPanel::builder("snippets").build(cx)
                }),
                window,
                cx,
            )
            .unwrap();
        let id = window.window_handle().window_id();
        let driver = RefreshDriver::new(host.clone(), id, cx);
        let sync = WindowSync::new(
            host,
            driver.clone(),
            source,
            PluginProviders::new(),
            Badges::default(),
            false,
            id,
        );
        attach(sync, driver, &mut workspace, window, cx);
        workspace
    })
}

fn open(window: WindowHandle<Workspace>, id: &ContributionId, cx: &mut TestAppContext) {
    window
        .update(cx, |workspace, window, cx| {
            workspace.open_panel(id, window, cx)
        })
        .unwrap();
    cx.update_window(*window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    cx.run_until_parked();
}

fn visibility(script: &Script) -> Vec<bool> {
    script
        .events()
        .iter()
        .filter_map(|event| match event {
            Event::VisibilityChanged { visible } => Some(*visible),
            _ => None,
        })
        .collect()
}

#[gpui_kit::test]
fn selecting_a_builtin_sibling_stops_the_guest_before_its_refresh_deadline(
    cx: &mut TestAppContext,
) {
    let script = Script::new();
    script.render_with(Ok(View {
        refresh: Some(Refresh::NextMinute),
        ..View::default()
    }));
    let window = workspace(&script, None, cx);
    open(window, &BOARD, cx);
    assert_eq!(visibility(&script), [true]);
    let calls = script.snapshots().len();

    open(window, &LIBRARY.id, cx);
    assert_eq!(visibility(&script), [true, false]);
    assert_eq!(script.snapshots().len(), calls + 1, "only the hide event");
    open(window, &BOARD, cx);
    assert_eq!(visibility(&script), [true, false, true]);
    assert!(
        script.snapshots().len() > calls + 2,
        "the panel refreshes on return"
    );

    open(window, &LIBRARY.id, cx);
    assert_eq!(visibility(&script), [true, false, true, false]);
    let calls = script.snapshots().len();
    cx.executor().advance_clock(Duration::from_secs(65));
    cx.run_until_parked();
    assert_eq!(
        script.snapshots().len(),
        calls,
        "the hidden guest stays idle"
    );
}

fn widget_calls(script: &Script) -> usize {
    script
        .snapshots()
        .iter()
        .filter(|snapshot| snapshot.context.kind == Kind::Widget)
        .count()
}

fn minute_view() -> Script {
    let script = Script::new();
    script.render_with(Ok(View {
        nodes: vec![nocterm_plugin_api::Node::new(
            nocterm_plugin_api::NodeKind::Text("Ready".into()),
        )],
        refresh: Some(Refresh::NextMinute),
    }));
    script
}

#[gpui_kit::test]
fn hiding_a_panel_does_not_render_an_unrelated_widget_before_its_deadline(cx: &mut TestAppContext) {
    let script = minute_view();
    let window = workspace(&script, Some(&OTHER_FACE), cx);
    open(window, &BOARD, cx);
    let visible = widget_calls(&script);
    assert!(
        visible > 1,
        "the widget has received a view and a visibility event"
    );

    open(window, &LIBRARY.id, cx);
    assert_eq!(visibility(&script).last(), Some(&false));
    assert_eq!(widget_calls(&script), visible);

    cx.executor().advance_clock(Duration::from_secs(65));
    cx.run_until_parked();
    assert_eq!(
        widget_calls(&script),
        visible + 1,
        "the widget keeps its timer"
    );
}

#[gpui_kit::test]
fn hiding_a_panel_refreshes_a_widget_of_the_same_guest(cx: &mut TestAppContext) {
    let script = minute_view();
    let window = workspace(&script, Some(&CLOCK_FACE), cx);
    open(window, &BOARD, cx);
    let visible = widget_calls(&script);
    assert!(
        visible > 1,
        "the widget has received a view and a visibility event"
    );

    open(window, &LIBRARY.id, cx);
    assert_eq!(visibility(&script).last(), Some(&false));
    assert_eq!(widget_calls(&script), visible + 1);
}
