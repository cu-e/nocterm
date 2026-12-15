//! Exercise the actual native blank header and the installed foreground opener.
use super::*;
use crate::test_support::{direct_spec, profile, workspace};
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Entity, TestAppContext, test::TestWindowExt as _,
};
use nocterm_workspace::test_support::SessionProbe;

fn install(
    window: AnyWindowHandle,
    workspace: &Entity<Workspace>,
    installed: &Installed,
    bar: &TabBar,
    spec: &SessionSpec,
    cx: &mut TestAppContext,
) {
    cx.update_window(window, |_, window, cx| {
        installed.settings().register::<TabSettings>(cx);
        workspace.update(cx, |workspace, cx| {
            crate::register(installed, workspace, window, cx).unwrap();
            bar.register(workspace, installed.settings().clone());
            let item = SessionProbe::new(spec.clone(), true, cx);
            workspace.add_item(item, window, cx);
        });
    })
    .unwrap();
    cx.run_until_parked();
}

fn open(window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.double_click("connection-free-header", cx);
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
async fn main_header_repeats_the_active_session_then_follows_the_latest_quick_connect(
    cx: &mut TestAppContext,
) {
    let (window, workspace, opened, installed) = workspace(cx);
    let mut active = direct_spec(&profile("Active"));
    active.options.term = Some("screen-256color".into());
    active.profile = None;
    install(
        window,
        &workspace,
        &installed,
        &TabBar::local(Some(installed.clone())),
        &active,
        cx,
    );
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click("connection-free-header", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(opened.borrow().is_empty());
    open(window, cx);
    assert_eq!(opened.borrow().as_slice(), [active.clone()]);
    let mut quick = active;
    quick.target.port = 2222;
    quick.title = quick.target.to_string().into();
    installed
        .connections()
        .clone()
        .update(cx, |store, cx| record_use(store, &quick, None, cx));
    cx.update(|cx| {
        installed.settings().update::<TabSettings>(cx, |settings| {
            settings.double_click = TabAction::Last;
        })
    })
    .await
    .unwrap();
    open(window, cx);
    assert_eq!(opened.borrow()[1], quick);
}

#[gpui_kit::test]
async fn saved_choice_uses_the_bound_account_and_never_redirects_an_unavailable_id(
    cx: &mut TestAppContext,
) {
    let (window, workspace, opened, installed) = workspace(cx);
    let mut saved = profile("Saved");
    saved.target.port = 2200;
    installed
        .connections()
        .clone()
        .update(cx, |store, cx| store.save_profile(saved.clone(), cx))
        .await
        .unwrap();
    let account = Rc::new(std::cell::Cell::new("one"));
    let current = account.clone();
    let bar = TabBar::hub(installed.clone(), move || Some(current.get().to_owned()));
    install(
        window,
        &workspace,
        &installed,
        &bar,
        &direct_spec(&profile("Active")),
        cx,
    );
    let id = saved.id.to_string();
    cx.update(|cx| {
        installed
            .settings()
            .update::<TabSettings>(cx, move |settings| {
                settings.double_click = TabAction::Saved;
                settings.profile = Some(id);
                settings.account = Some("one".to_owned());
            })
    })
    .await
    .unwrap();
    open(window, cx);
    assert_eq!(opened.borrow().as_slice(), [direct_spec(&saved)]);
    account.set("two");
    open(window, cx);
    assert_eq!(opened.borrow().len(), 1);
    assert!(workspace.read_with(cx, |workspace, _| workspace.new_tab_menu_is_open()));
}
