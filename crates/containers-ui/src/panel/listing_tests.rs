use super::*;
use crate::tests::{FakeHost, fixture};
use gpui_kit::{TestAppContext, WindowOptions, point, px, test::TestWindowExt as _};
use std::sync::{Arc, Mutex};

fn list_fixture(
    cx: &mut TestAppContext,
    count: usize,
) -> (
    crate::tests::Fixture,
    gpui_kit::AnyWindowHandle,
    Arc<FakeHost>,
) {
    let host = FakeHost::new(true);
    host.set_containers(&listing(count));
    host.set_images(r#"{"ID":"image-x","Repository":"nginx","Tag":"stable","Size":"7MB"}"#);
    let fixture = fixture(cx, Some(host.clone()));
    let handle = cx.update(|cx| {
        cx.open_window(WindowOptions::default(), |_, _| fixture.panel.clone())
            .unwrap()
    });
    (fixture, handle.into(), host)
}

fn listing(count: usize) -> String {
    (0..count)
        .map(|index| format!(
            r#"{{"ID":"c{index:04}","Image":"nginx","Names":"web-{index:04}","State":"running","Labels":"com.docker.compose.project=shop"}}"#
        ))
        .collect::<Vec<_>>()
        .join("\n")
}

fn wheel_list(cx: &mut TestAppContext, window: gpui_kit::AnyWindowHandle, ticks: usize) {
    cx.update_window(window, |_, window, cx| {
        for _ in 0..ticks {
            window.scroll(
                "containers-list",
                gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-96.))),
                cx,
            );
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn compacting_a_compose_project_reveals_images_and_its_members_can_be_restored(
    cx: &mut TestAppContext,
) {
    let (_, window, _) = list_fixture(cx, 96);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("container-c0000").is_some());
        assert!(window.try_find("container-c0095").is_none());

        window.click("project-shop", cx);
        assert!(window.try_find("container-c0000").is_none());
        window.click("containers-section-Images", cx);
        assert!(window.try_find("image-image-x").is_some());

        window.click("project-shop", cx);
        assert!(window.try_find("container-c0000").is_some());
        assert!(window.try_find("image-image-x").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_row_reached_by_scrolling_opens_logs_for_the_correct_container(cx: &mut TestAppContext) {
    let (fixture, window, _) = list_fixture(cx, 96);
    let opened = Arc::new(Mutex::new(Vec::new()));
    let recorded = opened.clone();
    fixture.workspace.update(cx, |workspace, _| {
        workspace.set_program_opener(move |_, spec, _, _| recorded.lock().unwrap().push(spec));
    });
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("container-c0095").is_none());
    })
    .unwrap();
    wheel_list(cx, window, 72);
    cx.update_window(window, |_, window, cx| {
        assert!(window.try_find("container-c0000").is_none());
        window.click("container-c0095", cx);
    })
    .unwrap();
    assert_eq!(
        opened.lock().unwrap()[0].program,
        Engine::Docker.logs("c0095")
    );
}

#[gpui_kit::test]
fn a_new_row_above_the_viewport_does_not_move_the_visible_container(cx: &mut TestAppContext) {
    let (_, window, host) = list_fixture(cx, 96);
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    wheel_list(cx, window, 12);
    let (visible, top) = cx
        .update_window(window, |_, window, _| {
            let midpoint = window.find("containers-list").bounds().center().y;
            (0..96)
                .find_map(|index| {
                    let id = format!("container-c{index:04}");
                    let bounds = window.try_find(id.clone())?.bounds();
                    (bounds.top() <= midpoint && midpoint < bounds.bottom())
                        .then_some((id, bounds.top()))
                })
                .unwrap()
        })
        .unwrap();

    host.set_containers(&format!("{}\n{}", listing(96),
        r#"{"ID":"new","Image":"nginx","Names":"aaa","State":"running","Labels":"com.docker.compose.project=shop"}"#));
    host.announce(&nocterm_containers_service::test_support::docker_event(
        "container",
        "create",
        "new",
    ));
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(visible).bounds().top(), top);
    })
    .unwrap();
    assert_eq!(host.count("docker ps"), 2);
}

#[gpui_kit::test]
#[ignore = "manual viewport performance benchmark"]
fn measure_scrolling_a_large_container_list(cx: &mut TestAppContext) {
    use std::{io::Write as _, time::Instant};

    let (_, window, _) = list_fixture(cx, 2048);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("container-c0000").is_some());
        assert!(window.try_find("container-c2047").is_none());
    })
    .unwrap();
    let start = Instant::now();
    wheel_list(cx, window, 60);
    let elapsed = start.elapsed();
    cx.update_window(window, |_, window, _| {
        assert!(window.try_find("container-c0000").is_none());
    })
    .unwrap();
    writeln!(
        std::io::stdout().lock(),
        "2048 containers, 60 wheel events: {elapsed:?}"
    )
    .unwrap();
}
