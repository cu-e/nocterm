//! Document membership can change without transferring terminal authority.
use super::*;
use nocterm_ai::{history::ContextId, storage::AgentStorageError, testing::StorageOperation};
use nocterm_project_model::ProjectId;
use std::cell::Cell;

fn enter(f: &Fixture, project: ProjectId, cx: &mut TestAppContext) {
    cx.update_window(f.handle, |_, window, cx| {
        super::seat_binding::project_seat(f, project, window, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
async fn switching_to_shared_history_orders_deletion_after_saves_and_restores_general(
    cx: &mut TestAppContext,
) {
    let private = Rc::new(Cell::new(true));
    let state = private.clone();
    let f = fixture_with_history(cx, 26., workspace_resolver(), image_deps(), move |_, _| {
        state.get()
    });
    lazy_start(&f, cx);
    new_chat(&f, cx);
    set_input(&f, "General draft", cx);
    let general = cx.update(|cx| f.panel.read(cx).current().unwrap());
    let project = ProjectId::from_bytes([7; 16]);
    enter(&f, project, cx);
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    let id = cx.update(|cx| thread.read(cx).chat_id().to_owned());
    let save = f.repository.block_next(StorageOperation::Save(id.clone()));
    thread.update(cx, |thread, cx| {
        thread.rename(Some("private".into()), cx);
        thread.save(cx);
    });
    cx.run_until_parked();
    assert!(
        f.repository
            .operations()
            .contains(&StorageOperation::Save(id.clone()))
    );
    thread.update(cx, |thread, cx| {
        thread.rename(Some("pending".into()), cx);
        thread.save(cx);
    });
    let runtime = f.installation.installed.runtime();
    let state = private.clone();
    let changed = cx.update(|cx| {
        runtime.change_workspace_history(
            vec![ContextId::Project(project)],
            move |_| {
                state.set(false);
                gpui_kit::Task::ready(Ok(()))
            },
            cx,
        )
    });
    cx.run_until_parked();
    assert!(private.get());
    assert!(
        !f.repository
            .operations()
            .contains(&StorageOperation::EraseWorkspaceHistory)
    );
    save.send(Ok(())).unwrap();
    cx.run_until_parked();
    changed.await.unwrap();
    thread.update(cx, |thread, cx| thread.save(cx));
    cx.run_until_parked();
    assert!(matches!(
        f.repository
            .transcript_in_scope(ContextId::Project(project), &id),
        Err(AgentStorageError::NotFound(_))
    ));
    cx.update(|cx| {
        assert_eq!(
            f.panel.read(cx).current().unwrap().entity_id(),
            general.entity_id()
        );
        assert_eq!(f.panel.read(cx).composer_text(cx).as_ref(), "General draft");
    });
    new_chat(&f, cx);
    cx.update(|cx| {
        let created = f.panel.read(cx).current().unwrap();
        assert_eq!(
            created.read(cx).document().key().scope(),
            ContextId::General
        );
        assert!(
            created.read(cx).composer().attachments().is_empty(),
            "the General terminal is not on this workspace surface"
        );
    });
}

#[gpui_kit::test]
async fn failed_workspace_erasure_does_not_publish_preferences_and_can_be_retried(
    cx: &mut TestAppContext,
) {
    let f = fixture(cx);
    let runtime = f.installation.installed.runtime();
    let project = ProjectId::from_bytes([8; 16]);
    enter(&f, project, cx);
    f.repository.fail_next(
        StorageOperation::EraseWorkspaceHistory,
        AgentStorageError::Interrupted,
    );
    let failed = cx.update(|cx| {
        runtime.change_workspace_history(
            vec![ContextId::Project(project)],
            |_| panic!("failed deletion published"),
            cx,
        )
    });
    cx.run_until_parked();
    assert!(failed.await.is_err());
    let retried = cx.update(|cx| {
        runtime.change_workspace_history(
            vec![ContextId::Project(project)],
            |_| gpui_kit::Task::ready(Ok(())),
            cx,
        )
    });
    cx.run_until_parked();
    retried.await.unwrap();
    assert_eq!(
        f.repository
            .operations()
            .iter()
            .filter(|op| **op == StorageOperation::EraseWorkspaceHistory)
            .count(),
        2
    );
}
