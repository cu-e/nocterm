use gpui::{AppContext as _, TestAppContext};
use nocterm_plugin_api::NodeKind;

use super::{FrameKind, Harness, PluginView, child, node, open, style, view};

#[test]
#[ignore = "manual release timing fixture"]
fn measure_changed_and_equal_plugin_view_handoffs() {
    use std::{hint::black_box, io::Write as _, time::Instant};

    let mut output = std::io::stdout().lock();
    for count in [8, 64, nocterm_plugin_api::MAX_NODES] {
        let snapshot = |first| {
            view(
                (0..count)
                    .map(|index| {
                        let line = if index == 0 { first } else { index };
                        node(NodeKind::Text(format!(
                            "{line:03} {}",
                            "A bounded plugin row with visible status and details. ".repeat(4)
                        )))
                    })
                    .collect(),
            )
        };
        let initial = snapshot(0).into_validated().unwrap();
        let mut legacy = PluginView::new(
            "Fixture",
            FrameKind::Panel,
            style(),
            Harness::default().hooks(),
        );
        let mut checked = PluginView::new(
            "Fixture",
            FrameKind::Panel,
            style(),
            Harness::default().hooks(),
        );
        legacy.show(initial.clone()).unwrap();
        assert!(checked.show_validated(snapshot(0).validated().unwrap()));
        let mut last = initial;
        for changes in [true, false] {
            let mut timings = [Vec::new(), Vec::new()];
            for step in 0..240 {
                let first = if changes { 1 + step % 2 } else { 2 };
                let raw = snapshot(first).into_validated().unwrap();
                let accepted = snapshot(first).validated().unwrap();
                let [legacy_timing, checked_timing] = &mut timings;
                let legacy_handoff = || {
                    let now = Instant::now();
                    let changed = last.nodes != raw.nodes;
                    if changed {
                        legacy.show(raw.clone()).unwrap();
                    }
                    last = raw;
                    legacy_timing.push(now.elapsed().as_nanos());
                    assert_eq!(changed, changes);
                };
                let checked_handoff = || {
                    let now = Instant::now();
                    let changed = checked.show_validated(black_box(accepted));
                    checked_timing.push(now.elapsed().as_nanos());
                    assert_eq!(changed, changes);
                };
                if step % 2 == 0 {
                    legacy_handoff();
                    checked_handoff();
                } else {
                    checked_handoff();
                    legacy_handoff();
                }
            }
            let [legacy, checked] = timings.map(|mut samples| {
                samples.sort_unstable();
                (samples[120], samples[228])
            });
            writeln!(
                output,
                "{count} nodes, changes={changes}, median/p95 ns, legacy={legacy:?}, checked={checked:?}"
            )
            .unwrap();
        }
    }
}

#[test]
#[ignore = "manual release timing fixture for the bounded grouped view"]
fn measure_installing_a_changing_grouped_view() {
    use std::{hint::black_box, io::Write as _, time::Instant};

    let mut plugin = PluginView::new(
        "Fixture",
        FrameKind::Panel,
        style(),
        Harness::default().hooks(),
    );
    let mut samples = Vec::with_capacity(2_000);
    for pass in 0..2_000 {
        let mut nodes = vec![node(NodeKind::Column)];
        while nodes.len() + 3 <= nocterm_plugin_api::MAX_NODES {
            let group = u16::try_from(nodes.len()).unwrap();
            nodes.push(child(0, NodeKind::Row));
            nodes.push(child(group, NodeKind::Meter((pass % 100) as u8)));
            nodes.push(child(group, NodeKind::Meter(50)));
        }
        let accepted = view(nodes).validated().unwrap();
        let start = Instant::now();
        let changed = plugin.show_validated(black_box(accepted));
        samples.push(start.elapsed().as_nanos());
        assert!(changed);
    }
    samples.sort_unstable();
    writeln!(
        std::io::stdout().lock(),
        "grouped view handoff median/p95 ns: {}/{}",
        samples[1_000],
        samples[1_900]
    )
    .unwrap();
}

#[gpui::test]
#[ignore = "manual release timing fixture for chart layout and paint"]
fn measure_redrawing_plugin_charts(cx: &mut TestAppContext) {
    use std::{io::Write as _, time::Instant};

    let chart = |index: u32| {
        node(NodeKind::Chart {
            series: [17, 29]
                .map(|step| (0..120).map(|point| (point * step + index) % 97).collect())
                .into(),
            max: None,
            span: Some(120),
        })
    };
    let (_, window, cx) = open(cx, FrameKind::Panel, view((0..6).map(chart).collect()));
    let mut samples = Vec::with_capacity(240);
    for pass in 0..256 {
        let next = view((pass..pass + 6).map(chart).collect());
        window
            .update(cx, |plugin, _, cx| {
                plugin.show(next).unwrap();
                cx.notify();
            })
            .unwrap();
        let duration = cx
            .update_window(*window, |_, window, cx| {
                window.refresh();
                let start = Instant::now();
                window.draw(cx).clear(cx);
                start.elapsed().as_nanos()
            })
            .unwrap();
        samples.extend((pass >= 16).then_some(duration));
    }
    samples.sort_unstable();
    writeln!(
        std::io::stdout().lock(),
        "six charts draw median/p95 ns: {}/{}",
        samples[120],
        samples[228]
    )
    .unwrap();
}
