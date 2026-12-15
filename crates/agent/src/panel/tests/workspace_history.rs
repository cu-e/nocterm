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

#[gpui_kit::test]
async fn an_empty_history_change_fences_claims_and_never_issues_a_delete(cx: &mut TestAppContext) {
    use nocterm_agent_runtime::DocumentClaimOutcome;
    let f = fixture(cx);
    let scope = ContextId::Project(ProjectId::from_bytes([9; 16]));
    let runtime = f.installation.installed.runtime().for_scope(scope);
    let check = f
        .repository
        .block_next(StorageOperation::InspectWorkspaceHistory);
    let published = Rc::new(Cell::new(false));
    let state = published.clone();
    let changed = cx.update(|cx| {
        runtime.if_workspace_history_empty(
            vec![scope],
            Some(Box::new(move |_| {
                state.set(true);
                gpui_kit::Task::ready(Ok(()))
            })),
            cx,
        )
    });
    cx.run_until_parked();
    assert!(!published.get());
    let claim = |cx: &mut App| {
        runtime
            .claim_document("pending".into(), f.workspace.entity_id(), cx)
            .unwrap()
    };
    assert!(matches!(cx.update(claim), DocumentClaimOutcome::Deleted));
    check.send(Ok(())).unwrap();
    cx.run_until_parked();
    assert!(changed.await.unwrap());
    assert!(published.get());
    let owned = cx.update(claim);
    assert!(matches!(owned, DocumentClaimOutcome::Owned(_)));
    let reserved = cx.update(|cx| runtime.if_workspace_history_empty(vec![scope], None, cx));
    assert!(!reserved.await.unwrap());
    drop(owned);
    assert!(
        !f.repository
            .operations()
            .contains(&StorageOperation::EraseWorkspaceHistory)
    );
}

#[gpui_kit::test]
async fn unavailable_storage_or_an_unsaved_workspace_draft_prevents_a_silent_switch(
    cx: &mut TestAppContext,
) {
    let f = fixture(cx);
    let project = ProjectId::from_bytes([10; 16]);
    let scope = ContextId::Project(project);
    let runtime = f.installation.installed.runtime().for_scope(scope);
    let attempt = |cx: &mut App| {
        runtime.if_workspace_history_empty(
            vec![scope],
            Some(Box::new(|_| panic!("history was not empty"))),
            cx,
        )
    };
    f.repository.fail_next(
        StorageOperation::InspectWorkspaceHistory,
        AgentStorageError::Interrupted,
    );
    let failed = cx.update(attempt);
    cx.run_until_parked();
    assert!(failed.await.is_err());
    enter(&f, project, cx);
    new_chat(&f, cx);
    set_input(&f, "private draft", cx);
    let protected = cx.update(attempt);
    cx.run_until_parked();
    assert!(!protected.await.unwrap());
    cx.update(|cx| {
        assert_eq!(f.panel.read(cx).composer_text(cx).as_ref(), "private draft");
        assert!(!runtime.history_is_clearing(cx));
    });
    assert!(
        !f.repository
            .operations()
            .contains(&StorageOperation::EraseWorkspaceHistory)
    );
}
