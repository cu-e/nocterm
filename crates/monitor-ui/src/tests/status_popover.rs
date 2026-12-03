//! The details popover opens toward the inside of the window from the zone that places it.
use super::*;
use crate::status::MonitorStatus;
use gpui_kit::{Bounds, Pixels, px, test::TestWindowExt as _};
use nocterm_plugin_model::Zone;
use nocterm_workspace::ZoneAware as _;

/// Shows the summary in the middle of the window, where either side has room.
struct Middle(Entity<MonitorStatus>);

impl Render for Middle {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().flex().pl(px(500.)).pt(px(300.)).child(self.0.clone())
    }
}

fn details_in(zone: Zone, cx: &mut TestAppContext) -> (Bounds<Pixels>, Bounds<Pixels>) {
    let (_, _, monitor) = fixture(cx, Some(FakeHost::new("Linux")));
    cx.run_until_parked();
    let (window, _) = cx.update(|cx| {
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
            let status = cx.new(|cx| MonitorStatus::new(monitor.clone(), cx));
            status.update(cx, |status, cx| status.set_zone(zone, cx));
            cx.new(|_| Middle(status))
        })
        .unwrap()
    });
    monitor.update(cx, |monitor, cx| monitor.set_open(true, cx));
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        (
            window.find("host-monitor").bounds(),
            window.find("host-monitor-details").bounds(),
        )
    })
    .unwrap()
}

#[gpui_kit::test]
fn a_left_zone_opens_the_details_rightwards_from_the_summary(cx: &mut TestAppContext) {
    let (summary, details) = details_in(Zone::Left, cx);
    assert!(
        (details.left() - summary.left()).abs() < px(16.),
        "{details:?} starts at {summary:?}"
    );
}

#[gpui_kit::test]
fn a_right_zone_opens_the_details_leftwards_from_the_summary(cx: &mut TestAppContext) {
    let (summary, details) = details_in(Zone::Right, cx);
    assert!(
        (details.right() - summary.right()).abs() < px(16.),
        "{details:?} ends at {summary:?}"
    );
}

fn dense_details(
    cores: usize,
    samples: usize,
    cx: &mut TestAppContext,
) -> (gpui_kit::AnyWindowHandle, Arc<FakeHost>) {
    let host = FakeHost::new("Linux");
    let (_, _, monitor, installed) = fixture_with_installation(cx, Some(host.clone()));
    cx.update(|cx| {
        installed
            .settings()
            .update::<MonitorSettings>(cx, |settings| {
                settings.history_points = 600;
                settings.details = vec![
                    MonitorMetric::Cpu,
                    MonitorMetric::Cores,
                    MonitorMetric::Memory,
                ];
            })
            .detach();
    });
    monitor.update(cx, |monitor, cx| monitor.set_open(true, cx));
    cx.run_until_parked();
    for time in 1..=samples {
        emit_reading(&host, cores, time, cx);
    }
    let (window, _) = cx.update(|cx| {
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
            let details = cx.new(|cx| crate::details::DetailsView::new(monitor.clone(), cx));
            cx.new(|_| Dense(details))
        })
        .unwrap()
    });
    (window, host)
}

struct Dense(Entity<crate::details::DetailsView>);

impl Render for Dense {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child(self.0.clone())
    }
}

fn emit_reading(host: &FakeHost, cores: usize, time: usize, cx: &mut TestAppContext) {
    use std::fmt::Write as _;

    let mut reading =
        format!("@@uptime\n{time}\n@@meminfo\nMemTotal: 10000\nMemAvailable: 6000\n@@stat\n");
    writeln!(reading, "cpu {} 0 0 {} 0 0 0 0", time * 90, time * 110).unwrap();
    for core in 0..cores {
        let busy = time * (10 + core % 51);
        writeln!(
            reading,
            "cpu{core} {busy} 0 0 {} 0 0 0 0",
            time * 100 - busy
        )
        .unwrap();
    }
    reading.push_str("@@end\n");
    host.print(&reading);
    cx.run_until_parked();
}

#[gpui_kit::test]
fn dense_core_details_keep_the_memory_section_reachable(cx: &mut TestAppContext) {
    let (window, _) = dense_details(512, 2, cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("host-monitor-section-Cores").visible());
        assert!(!window.find("host-monitor-section-Memory").visible());
        window.scroll(
            "host-monitor-details",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-6000.))),
            cx,
        );
        window.render_frame(cx);
        assert!(window.find("host-monitor-section-Memory").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
#[ignore = "manual timing of native GPUI details frames with dense monitor samples"]
fn measure_dense_monitor_details(cx: &mut TestAppContext) {
    use std::{io::Write as _, time::Instant};

    for cores in [12, 512] {
        let (window, host) = dense_details(cores, 602, cx);
        let mut timings = Vec::new();
        for time in 603..=642 {
            emit_reading(&host, cores, time, cx);
            let elapsed = cx
                .update_window(window, |_, window, cx| {
                    let started = Instant::now();
                    window.render_frame(cx);
                    started.elapsed()
                })
                .unwrap();
            timings.push(elapsed);
        }
        timings.sort_unstable();
        writeln!(
            std::io::stderr(),
            "{cores} cores, {:.3}ms p50, {:.3}ms p95 over {} frames",
            timings[20].as_secs_f64() * 1000.,
            timings[37].as_secs_f64() * 1000.,
            timings.len()
        )
        .unwrap();
    }
}
