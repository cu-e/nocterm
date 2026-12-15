//! Settings and the workspace editor both require an explicit destructive choice.
use super::{support::*, *};
use std::cell::RefCell;

type Erasures = Rc<RefCell<Vec<Vec<ContextId>>>>;
fn rig(cx: &mut TestAppContext) -> (Fixture, Erasures) {
    let calls = Erasures::default();
    let captured = calls.clone();
    let mut overridden = definition(2).to_draft();
    overridden.private_chat_history = Some(true);
    let rig = Fixture::with_installation(
        vec![definition(1), overridden.try_into().unwrap()],
        Arc::new(|_| Box::pin(async { Ok(()) })),
        move |installed| {
            installed.with_history_change(move |contexts, publish, cx| {
                captured.borrow_mut().push(contexts);
                publish(cx)
            })
        },
        Rc::new(NoTerminals),
        cx,
    );
    (rig, calls)
}

#[gpui_kit::test]
fn the_default_clears_only_inherited_histories_after_confirmation(cx: &mut TestAppContext) {
    let (rig, calls) = rig(cx);
    let (window, _page) = cx.update(|cx| {
        gpui_kit::open_window(Default::default(), cx, |window, cx| {
            cx.new(|cx| {
                crate::settings_page::WorkspacesPage::new(rig.installed.clone(), window, cx)
            })
        })
        .unwrap()
    });
    for action in ["cancel-history-change", "confirm-history-change"] {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("workspaces.private_chat_history", cx);
            window.render_frame(cx);
            assert!(calls.borrow().is_empty());
            window.click(action, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    assert_eq!(
        *calls.borrow(),
        [vec![ContextId::Project(definition(1).id())]]
    );
    cx.update(|cx| {
        assert!(!rig.installed.private_history(definition(1).id(), cx));
        assert!(rig.installed.private_history(definition(2).id(), cx));
    });
}

#[gpui_kit::test]
fn disabling_private_history_applies_only_when_the_workspace_is_saved(cx: &mut TestAppContext) {
    for temporary in [false, true] {
        let (rig, calls) = rig(cx);
        let definition = if temporary {
            definition(3)
        } else {
            definition(1)
        };
        let id = definition.id();
        cx.update_window(rig.window, |_, window, cx| {
            if temporary {
                rig.model.save_temporary(definition.clone(), cx).unwrap();
            }
            crate::editor::edit(
                rig.installed.clone(),
                definition.clone(),
                rig.workspace.downgrade(),
                window,
                cx,
            );
            window.render_frame(cx);
            window.click("project-section-ai", cx);
        })
        .unwrap();
        cx.run_until_parked();
        for action in ["cancel-history-change", "confirm-history-change"] {
            cx.update_window(rig.window, |_, window, cx| {
                window.render_frame(cx);
                window.click("workspace-history", cx);
                window.render_frame(cx);
                window.click(action, cx);
            })
            .unwrap();
            cx.run_until_parked();
            assert!(calls.borrow().is_empty());
        }
        cx.update_window(rig.window, |_, window, cx| {
            window.render_frame(cx);
            window.click("project-save", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(*calls.borrow(), [vec![ContextId::Project(id)]]);
        cx.update(|cx| {
            assert!(!rig.installed.private_history(id, cx));
            assert_eq!(rig.model.is_temporary(id, cx), temporary);
        });
    }
}

fn with_guard(rig: &Fixture, empty: Rc<std::cell::Cell<bool>>) -> Installed {
    rig.installed
        .clone()
        .with_empty_history_check(move |targets, publish, cx| {
            assert_eq!(targets, [ContextId::Project(definition(1).id())]);
            if !empty.get() {
                return gpui_kit::Task::ready(Ok(false));
            }
            let Some(publish) = publish else {
                return gpui_kit::Task::ready(Ok(true));
            };
            let saved = publish(cx);
            cx.spawn(async move |_| saved.await.map(|()| true))
        })
}

#[gpui_kit::test]
fn empty_private_history_needs_no_warning_and_save_rechecks_before_switching(
    cx: &mut TestAppContext,
) {
    for late_chat in [false, true] {
        let (rig, calls) = rig(cx);
        let empty = Rc::new(std::cell::Cell::new(true));
        let installed = with_guard(&rig, empty.clone());
        cx.update_window(rig.window, |_, window, cx| {
            crate::editor::edit(
                installed,
                definition(1),
                rig.workspace.downgrade(),
                window,
                cx,
            );
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(rig.window, |_, window, cx| {
            window.render_frame(cx);
            window.click("project-section-ai", cx);
            window.render_frame(cx);
            window.click("workspace-history", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(rig.window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("confirm-history-change").is_none());
            assert!(window.find("workspace-history-reset").visible());
            assert!(rig.installed.private_history(definition(1).id(), cx));
            empty.set(!late_chat);
            window.click("project-save", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(rig.window, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(
                rig.installed.private_history(definition(1).id(), cx),
                late_chat
            );
            assert_eq!(
                window.try_find("confirm-history-change").is_some(),
                late_chat
            );
        })
        .unwrap();
        assert!(calls.borrow().is_empty());
    }
}

#[gpui_kit::test]
fn default_change_skips_confirmation_only_when_every_inheriting_workspace_is_empty(
    cx: &mut TestAppContext,
) {
    for empty in [true, false] {
        let (rig, calls) = rig(cx);
        let installed = with_guard(&rig, Rc::new(std::cell::Cell::new(empty)));
        let (window, _page) = cx.update(|cx| {
            gpui_kit::open_window(Default::default(), cx, |window, cx| {
                cx.new(|cx| crate::settings_page::WorkspacesPage::new(installed, window, cx))
            })
            .unwrap()
        });
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("workspaces.private_chat_history", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.try_find("confirm-history-change").is_some(), !empty);
            assert_eq!(
                rig.installed.private_history(definition(1).id(), cx),
                !empty
            );
            assert!(rig.installed.private_history(definition(2).id(), cx));
        })
        .unwrap();
        assert!(calls.borrow().is_empty());
    }
}
