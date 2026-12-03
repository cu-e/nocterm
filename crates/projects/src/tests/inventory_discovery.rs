//! Demand, cancellation and reuse through the workspace wizard controls.
use super::{container_selection::inventory, support::*, *};
use nocterm_containers::Engine;
use nocterm_project_providers::testing::FakeProjectPreparation;

fn click(rig: &Fixture, id: &'static str, cx: &mut TestAppContext) {
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

fn pending_discovery(preparation: &FakeProjectPreparation) -> async_channel::Sender<()> {
    let (release, pending) = async_channel::bounded(1);
    preparation
        .suspend_discovery(Box::pin(async move {
            let _ = pending.recv().await;
        }))
        .unwrap();
    release
}

#[gpui_kit::test]
fn only_inventory_views_query_the_original_host_and_share_completed_results(
    cx: &mut TestAppContext,
) {
    let preparation = FakeProjectPreparation::default();
    preparation
        .inventory(vec![inventory(Engine::Docker)])
        .unwrap();
    let (rig, host, _) = Fixture::local(preparation.clone(), cx);
    click(&rig, "project-new", cx);
    click(&rig, "project-mode-new", cx);
    assert!(preparation.discovered().unwrap().is_empty());

    click(&rig, "project-image-Custom image", cx);
    let requested = preparation.discovered().unwrap();
    assert_eq!(requested.len(), 1);
    assert!(Arc::ptr_eq(&requested[0], &host));
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find(format!("project-local-image-sha256:{}", "a".repeat(64)))
                .is_some()
        );
    })
    .unwrap();

    click(&rig, "project-mode-existing", cx);
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find(format!("project-container-Docker-{:064x}", 1))
                .is_some()
        );
    })
    .unwrap();
    assert_eq!(preparation.discovered().unwrap().len(), 1);
}

#[gpui_kit::test]
fn hiding_local_images_cancels_discovery_and_reopening_the_source_retries(cx: &mut TestAppContext) {
    let preparation = FakeProjectPreparation::default();
    let first = pending_discovery(&preparation);
    let (rig, _, _) = Fixture::local(preparation.clone(), cx);
    click(&rig, "project-new", cx);
    click(&rig, "project-mode-new", cx);
    click(&rig, "project-image-Custom image", cx);
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("project-local-images-loading").is_some());
    })
    .unwrap();
    assert!(!first.is_closed());

    click(&rig, "project-image-source-registry", cx);
    assert!(first.is_closed());
    assert_eq!(preparation.discovered().unwrap().len(), 1);

    let second = pending_discovery(&preparation);
    click(&rig, "project-image-source-local", cx);
    assert_eq!(preparation.discovered().unwrap().len(), 2);
    assert!(!second.is_closed());
    click(&rig, "project-mode-direct", cx);
    assert!(second.is_closed());
}

#[gpui_kit::test]
fn closing_a_wizard_drops_its_pending_inventory_request(cx: &mut TestAppContext) {
    let preparation = FakeProjectPreparation::default();
    let pending = pending_discovery(&preparation);
    let (rig, _, _) = Fixture::local(preparation.clone(), cx);
    click(&rig, "project-new", cx);
    assert!(preparation.discovered().unwrap().is_empty());
    click(&rig, "project-mode-existing", cx);
    assert_eq!(preparation.discovered().unwrap().len(), 1);
    assert!(!pending.is_closed());
    click(&rig, "project-cancel", cx);
    assert!(pending.is_closed());
}
