//! The editor lays itself out inside the width it is given: the bar stays one line inside its
//! box and the tray stays below it, at a Settings page's width and at a narrow one.

use gpui_kit::{Bounds, Pixels, TestAppContext};

use super::{Fixture, open};

/// The widths tried: a wide window, a Settings page beside its navigation, a narrow window.
const WIDTHS: [f32; 3] = [1200., 660., 420.];

/// The widths at which the whole bar of the default layout fits, in full, packed or as icons.
const FITTING: [f32; 3] = [1200., 660., 580.];

fn overlap(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    let slack = gpui_kit::px(0.5);
    a.left() + slack < b.right()
        && b.left() + slack < a.right()
        && a.top() + slack < b.bottom()
        && b.top() + slack < a.bottom()
}

fn inside(inner: Bounds<Pixels>, outer: Bounds<Pixels>) -> bool {
    let slack = gpui_kit::px(0.5);
    inner.left() + slack >= outer.left()
        && inner.right() <= outer.right() + slack
        && inner.top() + slack >= outer.top()
        && inner.bottom() <= outer.bottom() + slack
}

fn bounds(fixture: &Fixture, id: &str, cx: &mut TestAppContext) -> Bounds<Pixels> {
    fixture.bounds(id, cx)
}

/// The chips of the bar preview that the default layout places.
const CHIPS: [&str; 10] = [
    "layout-preview:shell.servers",
    "layout-preview:shell.files",
    "layout-preview:shell.agent",
    "layout-preview:shell.notices",
    "layout-preview:shell.transfers",
    "layout-preview:tools.clock",
    "layout-preview:tools.cpu",
    "layout-preview:shell.terminal",
    "layout-preview:plain.note",
    "layout-preview:off.item",
];

fn centre_y(bounds: Bounds<Pixels>) -> f32 {
    f32::from(bounds.origin.y + bounds.size.height / 2.)
}

/// The chips of the preview in the frame, with their bounds.
fn chips(fixture: &Fixture, cx: &mut TestAppContext) -> Vec<(&'static str, Bounds<Pixels>)> {
    let mut found = Vec::new();
    for id in CHIPS {
        if fixture.has(id, cx) {
            found.push((id, bounds(fixture, id, cx)));
        }
    }
    found
}

#[gpui_kit::test]
fn the_bar_preview_is_one_line_inside_its_box_at_every_width(cx: &mut TestAppContext) {
    let fixture = open(cx);
    for width in FITTING {
        fixture.resize(width, cx);
        let editor = bounds(&fixture, "layout-editor", cx);
        let preview = bounds(&fixture, "layout-preview", cx);
        assert!(
            inside(preview, editor),
            "{width}: {preview:?} in {editor:?}"
        );
        let chips = chips(&fixture, cx);
        assert!(chips.len() >= 6, "{width}: the bar was drawn");
        let line = centre_y(chips[0].1);
        for (id, chip) in &chips {
            assert!(
                (centre_y(*chip) - line).abs() < 0.5,
                "{width}: {id} {chip:?} is not on the line at {line}"
            );
            assert!(
                inside(*chip, preview),
                "{width}: {id} {chip:?} in {preview:?}"
            );
        }
        for zone in ["left", "center", "right"] {
            let zone = bounds(&fixture, &format!("layout-preview-zone:{zone}"), cx);
            assert!(inside(zone, preview), "{width}: {zone:?} in {preview:?}");
            assert!((centre_y(zone) - line).abs() < 0.5, "{width}: {zone:?}");
        }
    }
}

#[gpui_kit::test]
fn the_bar_preview_names_its_chips_when_there_is_room_and_only_shows_icons_when_not(
    cx: &mut TestAppContext,
) {
    let fixture = open(cx);
    let id = "layout-preview:shell.transfers";

    fixture.resize(2800., cx);
    let roomy = bounds(&fixture, id, cx);
    fixture.resize(660., cx);
    let tight = bounds(&fixture, id, cx);

    assert!(
        roomy.size.width > tight.size.width + gpui_kit::px(20.),
        "{roomy:?} / {tight:?}"
    );
    assert!(fixture.has("layout-preview-line", cx), "one line in both");
}

#[gpui_kit::test]
fn the_bar_preview_keeps_the_zones_in_order_from_left_to_right(cx: &mut TestAppContext) {
    let fixture = open(cx);
    for width in FITTING {
        fixture.resize(width, cx);
        let left = bounds(&fixture, "layout-preview-zone:left", cx);
        let centre = bounds(&fixture, "layout-preview-zone:center", cx);
        let right = bounds(&fixture, "layout-preview-zone:right", cx);
        assert!(left.right() <= centre.left() + gpui_kit::px(0.5), "{width}");
        assert!(
            centre.right() <= right.left() + gpui_kit::px(0.5),
            "{width}"
        );
    }
}

#[gpui_kit::test]
fn the_bar_preview_in_a_very_narrow_box_scrolls_instead_of_wrapping(cx: &mut TestAppContext) {
    let fixture = open(cx);
    for width in [420., 180.] {
        fixture.resize(width, cx);
        let editor = bounds(&fixture, "layout-editor", cx);
        let preview = bounds(&fixture, "layout-preview", cx);
        assert!(
            inside(preview, editor),
            "{width}: {preview:?} in {editor:?}"
        );
        let chips = chips(&fixture, cx);
        let line = centre_y(chips[0].1);
        assert!(
            chips
                .iter()
                .all(|(_, chip)| (centre_y(*chip) - line).abs() < 0.5),
            "{width}: one line: {chips:?}"
        );
    }
}

#[gpui_kit::test]
fn the_tray_stays_below_the_bar_and_inside_the_editor(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.drag("layout-preview:tools.clock", "layout-tray", cx);
    for width in WIDTHS {
        fixture.resize(width, cx);
        let tray = bounds(&fixture, "layout-tray", cx);
        let preview = bounds(&fixture, "layout-preview", cx);
        let chip = bounds(&fixture, "layout-tray:tools.clock", cx);
        assert!(!overlap(tray, preview), "{width}: {tray:?} / {preview:?}");
        assert!(preview.bottom() <= tray.top(), "{width}: below");
        assert!(inside(chip, tray), "{width}: {chip:?} in {tray:?}");
        assert!(inside(tray, bounds(&fixture, "layout-editor", cx)));
    }
}

#[gpui_kit::test]
fn changing_the_layout_at_the_same_width_refits_the_preview(cx: &mut TestAppContext) {
    use nocterm_plugin_model::ContributionId;
    use nocterm_window_layout::{LayoutPreset, LayoutSettings, PresetId};

    let fixture = super::open_with(
        LayoutSettings {
            presets: vec![LayoutPreset {
                id: PresetId::new("p1"),
                name: "Spare".into(),
                tray: [
                    "shell.servers",
                    "shell.files",
                    "shell.agent",
                    "shell.terminal",
                    "tools.clock",
                    "tools.cpu",
                    "plain.note",
                    "off.item",
                ]
                .map(ContributionId::new)
                .into(),
                ..LayoutPreset::default()
            }],
            ..LayoutSettings::default()
        },
        cx,
    );
    fixture.resize(660., cx);
    let id = "layout-preview:shell.transfers";
    let tight = bounds(&fixture, id, cx).size.width;
    fixture.click("layout-choice:p1", cx);
    let roomy = bounds(&fixture, id, cx).size.width;
    assert!(roomy > tight + gpui_kit::px(20.), "{roomy:?} / {tight:?}");

    fixture.click("layout-choice:default", cx);
    assert_eq!(bounds(&fixture, id, cx).size.width, tight);
}

#[gpui_kit::test]
#[ignore = "manual layout editor resize workload"]
fn measure_preview_during_repeated_resizes(cx: &mut TestAppContext) {
    use std::io::Write as _;

    let fixture = open(cx);
    let mut elapsed = Vec::new();
    for _ in 0..7 {
        let start = std::time::Instant::now();
        for width in (1..=24).chain((1..=24).rev()) {
            fixture.resize(250. + width as f32 * 48., cx);
        }
        elapsed.push(start.elapsed());
    }
    elapsed.sort_unstable();
    let preview = bounds(&fixture, "layout-preview", cx);
    let tray = bounds(&fixture, "layout-tray", cx);
    assert!(preview.bottom() <= tray.top());
    assert_eq!(
        fixture.stored(cx),
        nocterm_window_layout::LayoutSettings::default()
    );
    writeln!(
        std::io::stdout().lock(),
        "48 preview resizes per sample, median {:?}",
        elapsed[3]
    )
    .unwrap();
}

#[gpui_kit::test]
#[ignore = "manual layout editor profile of settings publications and subsequent frames"]
fn measure_layout_editor_publications(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    use nocterm_plugin_enablement::PluginEnablement;
    use nocterm_plugin_model::{ContributionId, PluginId};
    use nocterm_ui::TerminalSettings;
    use nocterm_window_layout::{LayoutPreset, LayoutSettings, PresetId};
    use std::io::Write as _;

    let count = std::env::var("NOCTERM_PROFILE_PRESETS")
        .map_or(Ok(32), |count| count.parse::<usize>())
        .unwrap();
    let fixture = super::open_with(
        LayoutSettings {
            presets: (1..=count)
                .map(|i| LayoutPreset {
                    id: PresetId::from_owned(format!("p{i}")),
                    name: format!("Saved layout {i}"),
                    tray: ["shell.files", "plain.note"]
                        .map(ContributionId::new)
                        .into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        },
        cx,
    );
    cx.update(|cx| fixture.settings.register::<TerminalSettings>(cx));
    for mode in ["unrelated", "enablement"] {
        for sample in 0..7 {
            let start = std::time::Instant::now();
            for i in 0..32 {
                let receipt = cx.update(|cx| {
                    if mode == "unrelated" {
                        fixture
                            .settings
                            .update::<TerminalSettings>(cx, move |settings| {
                                settings.scrollback_lines = 10_001 + i % 2;
                            })
                    } else {
                        fixture
                            .settings
                            .update::<PluginEnablement>(cx, move |settings| {
                                settings.disabled.retain(|id| id.as_str() != "tools");
                                if i % 2 == 0 {
                                    settings.disabled.push(PluginId::new("tools"));
                                }
                            })
                    }
                });
                cx.foreground_executor().block_test(receipt).unwrap();
                fixture.frame(cx, |window, _| {
                    assert!(window.try_find("layout-preview").is_some());
                });
            }
            writeln!(
                std::io::stdout().lock(),
                "mode={mode} sample={sample} presets={count} elapsed_ns={}",
                start.elapsed().as_nanos()
            )
            .unwrap();
        }
    }
}
