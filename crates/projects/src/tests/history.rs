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
