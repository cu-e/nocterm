//! Long engine data remains readable while exact identity controls selection.
use super::{support::*, *};
use nocterm_containers::{Container, Engine, Image, State};
use nocterm_project_providers::{
    EngineInventory, PreparedProject, SetupMode, testing::FakeProjectPreparation,
};

pub(super) fn inventory(engine: Engine) -> EngineInventory {
    let digest = format!("sha256:{}", "a".repeat(64));
    EngineInventory {
        engine,
        containers: Ok((1..=12)
            .map(|index| Container {
                id: format!("{index:064x}"),
                name: format!("team-workspace-{index}-with-a-deliberately-long-container-name"),
                image: if index == 1 {
                    digest.clone()
                } else {
                    format!("sha256:{}", "b".repeat(64))
                },
                state: State::Running,
                status: "Up 3 hours (healthy) with an unusually long engine status summary".into(),
                project: None,
                service: None,
            })
            .collect()),
        images: Ok(vec![Image {
            id: digest,
            repository: Some("registry.example/team/debian-development".into()),
            tag: Some("stable".into()),
            size: "2GB".into(),
            created: "today".into(),
        }]),
    }
}
fn assert_rows_fit(window: &gpui_kit::Window) {
    use gpui_kit::px;
    let first = format!("project-container-Docker-{:064x}", 1);
    let second = format!("project-container-Docker-{:064x}", 2);
    let row = window.find(first.clone()).bounds();
    let name = window.find(format!("{first}-name")).bounds();
    let image = window.find(format!("{first}-image")).bounds();
    let status = window.find(format!("{first}-status")).bounds();
    let list = window.find("project-container-list").bounds();
    assert!(row.size.height > px(50.));
    assert!(name.bottom() <= image.top());
    assert!(image.bottom() <= status.top());
    assert!(status.bottom() <= row.bottom());
    assert!(row.bottom() <= window.find(second.clone()).bounds().top());
    assert!(status.right() <= row.right());
    assert!(list.size.height <= px(208.));
    assert!(list.bottom() <= window.find("project-form-body").bounds().bottom());
    assert!(window.find("project-form-footer").bounds().bottom() <= window.viewport_size().height);
    assert!(
        window
            .find(first)
            .label()
            .unwrap()
            .contains(&"a".repeat(64))
    );
}

#[gpui_kit::test]
fn local_attach_preserves_the_selected_engine_and_full_container_id(cx: &mut TestAppContext) {
    let preparation = FakeProjectPreparation::default();
    preparation
        .inventory(vec![inventory(Engine::Docker), inventory(Engine::Podman)])
        .unwrap();
    preparation
        .respond(Ok(PreparedProject {
            target: definition(20).target().clone(),
            owned: None,
        }))
        .unwrap();
    let (rig, exec, _) = Fixture::local(preparation.clone(), cx);
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("project-new", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        fill(window, "project-name", "Selected container", cx);
        wizard_field(window, "project-mode-existing", cx);
        window.click("project-mode-existing", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        assert_rows_fit(window);
        let selected = format!("project-container-Docker-{:064x}", 2);
        window.click(selected.clone(), cx);
        window.render_frame(cx);
        assert_eq!(window.find(selected).checked(), Some(true));
        create_workspace(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
    let requests = preparation.requests().unwrap();
    assert_eq!(requests[0].host, HostLocator::Local);
    assert!(matches!(&requests[0].mode, SetupMode::Attach {
        engine: Engine::Docker, container, ..
    } if container == &format!("{:064x}", 2)));
    assert!(Arc::ptr_eq(&preparation.prepared().unwrap()[0], &exec));
}

pub(super) fn native_installation(
    cx: &mut gpui_kit::HeadlessAppContext,
    preparation: FakeProjectPreparation,
    search: nocterm_project_providers::testing::FakeImageSearch,
) -> Installed {
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        gpui_kit::init(cx);
        gpui_kit::component::Theme::change(gpui_kit::component::ThemeMode::Dark, None, cx);
        cx.set_global(Design::new(DesignTokens::builtin()));
        let model = ProjectsHandle::install(
            PreparedProjects::loaded(Ok(Some(Catalog::default())), true),
            Arc::new(|_| Box::pin(async { Ok(()) })),
            Arc::new(testing::SequenceProjectMetadata::new(10_000, 123)),
            &nocterm_store::ShutdownCoordinator::default(),
            cx,
        )
        .unwrap();
        init(
            model,
            Rc::new(nocterm_workspace::test_support::ProjectTerminalProbe::default()),
            nocterm_store::SettingsConfig::in_memory(Default::default()).install(cx),
            cx,
        )
        .with_image_search(Arc::new(search))
        .with_preparation(Arc::new(preparation))
        .with_local_host(Some(
            Arc::new(nocterm_session::testing::FakeExec::default()),
        ))
    })
}
pub(super) fn native_window(
    cx: &mut gpui_kit::HeadlessAppContext,
) -> (AnyWindowHandle, Entity<Workspace>) {
    let (window, workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            gpui_kit::WindowOptions {
                window_bounds: Some(gpui_kit::WindowBounds::Windowed(gpui_kit::Bounds::new(
                    gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)),
                    gpui_kit::size(gpui_kit::px(1000.), gpui_kit::px(800.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| {
                cx.new(|cx| {
                    Workspace::new(
                        nocterm_workspace::test_support::deps_for(&[&crate::plugin::PLUGIN], cx),
                        window,
                        cx,
                    )
                })
            },
        )
        .unwrap()
    });
    (window, workspace)
}
#[test]
fn shaped_container_rows_keep_separate_lines_and_a_reachable_footer() {
    let screenshot = std::env::var_os("NOCTERM_PROJECT_PICKER_SCREENSHOT");
    let render = screenshot.is_some();
    let mut cx = gpui_kit::HeadlessAppContext::with_platform(
        gpui_kit::platform::current_platform(true).text_system(),
        Arc::new(nocterm_ui::Assets::with_marks(crate::marks())),
        move || {
            if render {
                gpui_kit::platform::current_headless_renderer()
            } else {
                Ok(None)
            }
        },
    );
    let preparation = FakeProjectPreparation::default();
    preparation
        .inventory(vec![inventory(Engine::Docker), inventory(Engine::Podman)])
        .unwrap();
    let search = nocterm_project_providers::testing::FakeImageSearch::default();
    search
        .respond(Ok(vec![
            super::image_selection::registry_image("debian"),
            super::image_selection::registry_image("team/debian-development"),
        ]))
        .unwrap();
    let installed = native_installation(&mut cx, preparation, search);
    let (window, workspace) = native_window(&mut cx);
    cx.update_window(window, |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            register(workspace, &installed, window, cx).unwrap();
        });
        window.activate_window();
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click("project-new", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        wizard_field(window, "project-mode-existing", cx);
        window.click("project-mode-existing", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("project-container-Docker-{:064x}", 2), cx);
        window.render_frame(cx);
        assert_rows_fit(window);
    })
    .unwrap();
    cx.advance_clock(std::time::Duration::from_millis(250));
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    if let Some(path) = screenshot.as_ref() {
        cx.capture_screenshot(window).unwrap().save(path).unwrap();
    }
    super::image_selection::native_creation_variants(&mut cx, window, screenshot.as_deref());
}

#[gpui_kit::test]
fn container_search_matches_name_full_id_image_and_engine_without_changing_selection(
    cx: &mut TestAppContext,
) {
    let preparation = FakeProjectPreparation::default();
    preparation
        .inventory(vec![inventory(Engine::Docker), inventory(Engine::Podman)])
        .unwrap();
    preparation
        .respond(Ok(PreparedProject {
            target: definition(20).target().clone(),
            owned: None,
        }))
        .unwrap();
    let (rig, _, _) = Fixture::local(preparation.clone(), cx);
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("project-new", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("project-mode-existing", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        fill(window, "project-container-search", "Podman", cx);
        window.render_frame(cx);
        window.click(format!("project-container-Podman-{:064x}", 2), cx);
        for query in [
            "team-workspace-1-",
            &format!("{:064x}", 1),
            "debian-development",
            "DOCKER",
        ] {
            fill(window, "project-container-search", query, cx);
            window.render_frame(cx);
            assert!(
                window
                    .try_find(format!("project-container-Docker-{:064x}", 1))
                    .is_some(),
                "{query}"
            );
        }
        assert!(
            window
                .try_find(format!("project-container-Podman-{:064x}", 2))
                .is_none()
        );
        assert!(
            window
                .find("project-container-selected")
                .label()
                .unwrap()
                .ends_with(&format!("{:064x}", 2))
        );
        fill(window, "project-container-search", "does-not-exist", cx);
        window.render_frame(cx);
        assert!(window.try_find("project-container-no-matches").is_some());
        fill(window, "project-container-search", "", cx);
        window.render_frame(cx);
        assert!(window.try_find("project-container-no-matches").is_none());
        fill(window, "project-container-search", "Podman", cx);
        window.render_frame(cx);
        assert_eq!(
            window
                .find(format!("project-container-Podman-{:064x}", 2))
                .checked(),
            Some(true)
        );
        window.click("project-next", cx);
        window.render_frame(cx);
        fill(window, "project-name", "Filtered selection", cx);
        window.click("project-save", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(
        matches!(&preparation.requests().unwrap()[0].mode, SetupMode::Attach { engine: Engine::Podman, container, root: Some(root) } if container == &format!("{:064x}", 2) && root.as_str() == "/home")
    );
}

#[gpui_kit::test]
fn container_search_keeps_independent_engine_errors_visible(cx: &mut TestAppContext) {
    let preparation = FakeProjectPreparation::default();
    let mut podman = inventory(Engine::Podman);
    podman.containers = Err(nocterm_containers::ContainersError::Unsupported);
    preparation
        .inventory(vec![inventory(Engine::Docker), podman])
        .unwrap();
    let (rig, _, _) = Fixture::local(preparation, cx);
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("project-new", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("project-mode-existing", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        fill(window, "project-container-search", "missing", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("project-container-engine-error-Podman")
                .is_some()
        );
        assert!(window.try_find("project-container-no-matches").is_some());
    })
    .unwrap();
}

fn dense_inventory(count: usize) -> EngineInventory {
    EngineInventory {
        engine: Engine::Docker,
        containers: Ok((0..count)
            .map(|index| Container {
                id: format!("c{index:05}"),
                name: format!("audit-workspace-{index:05}"),
                image: format!("sha256:{index:064x}"),
                state: State::Running,
                status: "Up 3 hours".into(),
                project: None,
                service: None,
            })
            .collect()),
        images: Ok((0..count)
            .map(|index| Image {
                id: format!("sha256:{index:064x}"),
                repository: Some(format!("registry.example/team/workspace-{index:05}")),
                tag: Some("stable".into()),
                size: "2GB".into(),
                created: "today".into(),
            })
            .collect()),
    }
}

fn scroll_inventory(window: &mut gpui_kit::Window, steps: usize, cx: &mut App) {
    use gpui_kit::{ScrollDelta, point, px};

    for _ in 0..steps {
        window.scroll(
            "project-container-list",
            ScrollDelta::Pixels(point(px(0.), px(-84.))),
            cx,
        );
    }
}

fn row_at_list_center(window: &gpui_kit::Window, index: usize) -> bool {
    let midpoint = window.find("project-container-list").bounds().center().y;
    window
        .try_find(format!("project-container-Docker-{index:064x}"))
        .is_some_and(|row| {
            let bounds = row.bounds();
            bounds.top() <= midpoint && midpoint < bounds.bottom()
        })
}

#[gpui_kit::test]
#[ignore = "manual workstation inventory benchmark"]
fn measure_filtering_and_scrolling_a_large_container_inventory(cx: &mut TestAppContext) {
    use std::{io::Write as _, time::Instant};

    let count = std::env::var("NOCTERM_PROJECT_BENCH_ROWS")
        .map(|value| value.parse::<usize>().unwrap())
        .unwrap_or(2048);
    let preparation = FakeProjectPreparation::default();
    preparation.inventory(vec![dense_inventory(count)]).unwrap();
    let (rig, _, _) = Fixture::local(preparation, cx);
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("project-new", cx);
    })
    .unwrap();
    cx.run_until_parked();
    let start = Instant::now();
    cx.update_window(rig.window, |_, window, cx| {
        window.click("project-mode-existing", cx)
    })
    .unwrap();
    cx.run_until_parked();
    let (entry, misses, scroll) = cx
        .update_window(rig.window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("project-container-Docker-c00000").is_some());
            let entry = start.elapsed();
            let start = Instant::now();
            for index in 0..6 {
                fill(
                    window,
                    "project-container-search",
                    &format!("absent-{index}"),
                    cx,
                );
                window.render_frame(cx);
                assert!(window.try_find("project-container-no-matches").is_some());
            }
            let misses = start.elapsed();
            let query = format!("workspace-{:05}:stable", count - 1);
            fill(window, "project-container-search", &query, cx);
            window.render_frame(cx);
            assert!(
                window
                    .try_find(format!("project-container-Docker-c{:05}", count - 1))
                    .is_some()
            );
            fill(window, "project-container-search", "", cx);
            window.render_frame(cx);
            let start = Instant::now();
            scroll_inventory(window, 12, cx);
            (entry, misses, start.elapsed())
        })
        .unwrap();
    writeln!(
        std::io::stdout().lock(),
        "{count} containers and images: open {entry:?}, 6 search misses {misses:?}, 12 scroll steps {scroll:?}"
    )
    .unwrap();
}

#[gpui_kit::test]
fn an_offscreen_container_can_be_scrolled_to_and_used_after_filtering_it_out(
    cx: &mut TestAppContext,
) {
    let preparation = FakeProjectPreparation::default();
    let mut inventory = dense_inventory(120);
    for (index, container) in inventory
        .containers
        .as_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        container.id = format!("{index:064x}");
    }
    preparation.inventory(vec![inventory]).unwrap();
    preparation
        .respond(Ok(PreparedProject {
            target: definition(20).target().clone(),
            owned: None,
        }))
        .unwrap();
    let (rig, exec, _) = Fixture::local(preparation.clone(), cx);
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("project-new", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.click("project-mode-existing", cx)
    })
    .unwrap();
    cx.run_until_parked();
    let selected = cx
        .update_window(rig.window, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window
                    .try_find(format!("project-container-Docker-{:064x}", 0))
                    .is_some()
            );
            assert!(
                window
                    .try_find(format!("project-container-Docker-{:064x}", 15))
                    .is_none()
            );
            scroll_inventory(window, 14, cx);
            assert!(
                window
                    .try_find(format!("project-container-Docker-{:064x}", 0))
                    .is_none()
            );
            let selected = (1..120)
                .find(|index| row_at_list_center(window, *index))
                .unwrap();
            window.click(format!("project-container-Docker-{selected:064x}"), cx);
            fill(
                window,
                "project-container-search",
                "no-matching-inventory-entry",
                cx,
            );
            window.render_frame(cx);
            assert!(window.try_find("project-container-no-matches").is_some());
            assert!(
                window
                    .find("project-container-selected")
                    .label()
                    .unwrap()
                    .contains(&format!("audit-workspace-{selected:05}"))
            );
            window.click("project-next", cx);
            window.render_frame(cx);
            fill(window, "project-name", "Offscreen workspace", cx);
            window.click("project-save", cx);
            selected
        })
        .unwrap();
    cx.run_until_parked();
    assert!(matches!(&preparation.requests().unwrap()[0].mode,
        SetupMode::Attach { engine: Engine::Docker, container, .. } if container == &format!("{selected:064x}")));
    assert!(Arc::ptr_eq(&preparation.prepared().unwrap()[0], &exec));
}

#[gpui_kit::test]
fn refreshing_the_host_replaces_search_aliases_and_updates_the_selected_name(
    cx: &mut TestAppContext,
) {
    let preparation = FakeProjectPreparation::default();
    let initial = inventory(Engine::Docker);
    let mut refreshed = inventory(Engine::Docker);
    refreshed.containers.as_mut().unwrap()[0].name = "renamed container".into();
    let images = refreshed.images.as_mut().unwrap();
    let mut new_alias = images[0].clone();
    new_alias.tag = Some("refreshed-tag".into());
    images[0].tag = Some("primary-tag".into());
    images.push(new_alias);
    preparation.inventory(vec![initial]).unwrap();
    preparation.inventory(vec![refreshed]).unwrap();
    let (rig, _, _) = Fixture::local(preparation, cx);
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("project-new", cx);
    })
    .unwrap();
    cx.run_until_parked();
    let id = format!("project-container-Docker-{:064x}", 1);
    cx.update_window(rig.window, |_, window, cx| {
        window.click("project-mode-existing", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        fill(window, "project-container-search", "development:stable", cx);
        window.render_frame(cx);
        window.click(id.clone(), cx);
        window.click("project-container-refresh", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(id.clone()).is_none());
        assert!(window.try_find("project-container-no-matches").is_some());
        assert!(
            window
                .find("project-container-selected")
                .label()
                .unwrap()
                .contains("renamed container")
        );
        fill(
            window,
            "project-container-search",
            "DEVELOPMENT:REFRESHED-TAG",
            cx,
        );
        window.render_frame(cx);
        assert_eq!(window.find(id).checked(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn an_inserted_container_during_refresh_keeps_the_current_rows_in_view(cx: &mut TestAppContext) {
    let preparation = FakeProjectPreparation::default();
    let count = 80;
    preparation.inventory(vec![dense_inventory(count)]).unwrap();
    let mut updated = dense_inventory(count);
    let rows = updated.containers.as_mut().unwrap();
    let mut before_first = rows[0].clone();
    before_first.id = "inserted".into();
    rows.insert(0, before_first);
    preparation.inventory(vec![updated]).unwrap();
    let (rig, _, _) = Fixture::local(preparation, cx);
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("project-new", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.click("project-mode-existing", cx)
    })
    .unwrap();
    cx.run_until_parked();
    let (row, top) = cx
        .update_window(rig.window, |_, window, cx| {
            window.render_frame(cx);
            scroll_inventory(window, 9, cx);
            let center = window.find("project-container-list").bounds().center().y;
            let visible = (1..count).find_map(|index| {
                let id = format!("project-container-Docker-c{index:05}");
                let bounds = window.try_find(id.clone())?.bounds();
                (bounds.top() <= center && center < bounds.bottom()).then_some((id, bounds.top()))
            });
            window.click("project-container-refresh", cx);
            visible.unwrap()
        })
        .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(row).bounds().top(), top);
    })
    .unwrap();
}
