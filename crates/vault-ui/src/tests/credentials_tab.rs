//! The Credentials tab: a password added under a name, renamed, detached from a server.
use super::*;

fn unlocked_on_credentials(
    cx: &mut TestAppContext,
) -> (gpui_kit::AnyWindowHandle, Arc<ScriptedVaultAccess>) {
    let (handle, _, service) = setup(cx);
    block_on(service.create(Secret::new("master password"))).unwrap();
    drain(cx);
    tab(handle, 1, cx);
    drain(cx);
    (handle, service)
}

fn listed(service: &ScriptedVaultAccess) -> Vec<nocterm_vault::CredentialInfo> {
    block_on(service.list()).unwrap()
}

#[gpui_kit::test]
fn a_password_added_under_a_name_signs_in_to_no_server_until_one_chooses_it(
    cx: &mut TestAppContext,
) {
    let (handle, service) = unlocked_on_credentials(cx);
    click(handle, "vault-add-password", cx);
    click(handle, "vault-add-confirm", cx);
    drain(cx);
    assert!(
        listed(&service).is_empty(),
        "a name and a password are needed"
    );
    type_field(handle, "vault-new-label", "Office", cx);
    type_field(handle, "vault-new-password", "shared secret", cx);
    click(handle, "vault-add-confirm", cx);
    drain(cx);
    let records = listed(&service);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].label, "Office");
    assert_eq!(records[0].binding, CredentialBinding::password([]));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            !gpui_kit::component::WindowExt::has_active_dialog(window, cx),
            "the dialog closes once it is kept"
        );
        assert!(window.try_find(("vault-rename", 0usize)).is_some());
    })
    .unwrap();
    toggle_reveal(handle, 0, cx);
    assert!(
        revealed(handle, 0, cx),
        "an unattached password is still viewable"
    );
    toggle_reveal(handle, 0, cx);
    assert!(!revealed(handle, 0, cx));
}

#[gpui_kit::test]
fn the_search_narrows_the_list_by_name_or_server(cx: &mut TestAppContext) {
    let (handle, service) = unlocked_on_credentials(cx);
    for (label, host) in [("Office", "office.example"), ("Lab", "lab.example")] {
        block_on(service.put(
            None,
            label.into(),
            CredentialBinding::password([Target::new("ops", host, 22)]),
            Secret::new("pw"),
        ))
        .unwrap();
    }
    click(handle, "vault-refresh", cx);
    drain(cx);
    let shown = |cx: &mut TestAppContext| {
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            (0..3usize)
                .filter(|index| window.try_find(("vault-rename", *index)).is_some())
                .count()
        })
        .unwrap()
    };
    assert_eq!(shown(cx), 2);
    type_field(handle, "vault-search", "lab.ex", cx);
    assert_eq!(shown(cx), 1, "a server's address finds its password");
    type_field(handle, "vault-search", "nothing", cx);
    assert_eq!(shown(cx), 0);
}

#[gpui_kit::test]
fn a_credential_is_renamed_and_a_shared_password_detached_from_one_server(cx: &mut TestAppContext) {
    let (handle, service) = unlocked_on_credentials(cx);
    let (a, b) = (
        Target::new("ops", "a.test", 22),
        Target::new("ops", "b.test", 22),
    );
    let id = block_on(service.put(
        None,
        "Office".into(),
        CredentialBinding::password([a.clone(), b.clone()]),
        Secret::new("shared secret"),
    ))
    .unwrap();
    click(handle, "vault-refresh", cx);
    drain(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("vault-detach-0-1").is_some());
        window.click(("vault-rename", 0usize), cx);
        window.render_frame(cx);
        window.press("ctrl-a", cx);
        window.input("Office VPN", cx);
        window.press("enter", cx);
    })
    .unwrap();
    drain(cx);
    assert_eq!(listed(&service)[0].label, "Office VPN");
    click(handle, "vault-detach-0-0", cx);
    drain(cx);
    let record = &listed(&service)[0];
    assert_eq!(record.binding, CredentialBinding::password([b.clone()]));
    assert_eq!(record.label, "Office VPN");
    // The secret stays: the password still signs in to the other server.
    let asked = CredentialBinding::password([b]);
    assert_eq!(
        block_on(service.get(id, asked)).unwrap().expose(),
        "shared secret"
    );
    assert!(block_on(service.get(id, CredentialBinding::password([a]))).is_err());
}

fn seed_credentials(service: &ScriptedVaultAccess, count: usize) -> nocterm_session::CredentialId {
    let mut last = None;
    for index in 0..count {
        let host = format!("lab-{index:04}.example");
        last = Some(
            block_on(service.put(
                None,
                format!("Synthetic credential {index:04}"),
                CredentialBinding::password([Target::new("ops", host, 2222)]),
                Secret::new("synthetic test password"),
            ))
            .unwrap(),
        );
    }
    last.unwrap()
}

#[gpui_kit::test]
fn finding_a_server_after_scrolling_renames_its_credential(cx: &mut TestAppContext) {
    use gpui_kit::{ScrollDelta, point, px};

    let (handle, service) = unlocked_on_credentials(cx);
    let last = seed_credentials(&service, 96);
    click(handle, "vault-refresh", cx);
    drain(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let search_bounds = window.find("vault-search").bounds();
        assert!(window.try_find(("vault-rename", 0usize)).is_some());
        assert!(window.try_find(("vault-rename", 95usize)).is_none());
        for _ in 0..12 {
            window.scroll(
                "vault-credential-results",
                ScrollDelta::Pixels(point(px(0.), px(-100.))),
                cx,
            );
        }
        assert!(window.try_find(("vault-rename", 0usize)).is_none());
        assert_eq!(window.find("vault-search").bounds(), search_bounds);
    })
    .unwrap();

    type_field(handle, "vault-search", "OPS@LAB-0095.EXAMPLE:2222", cx);
    drain(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("vault-rename", 1usize)).is_none());
        window.click(("vault-rename", 0usize), cx);
        window.render_frame(cx);
        window.press("ctrl-a", cx);
        window.input("Selected by server", cx);
        window.press("enter", cx);
    })
    .unwrap();
    drain(cx);
    let renamed = listed(&service)
        .into_iter()
        .find(|record| record.id == last)
        .unwrap();
    assert_eq!(renamed.label, "Selected by server");
}

#[gpui_kit::test]
fn scrolling_a_rename_editor_out_of_view_preserves_its_keyboard_focus(cx: &mut TestAppContext) {
    use gpui_kit::{ScrollDelta, point, px, size};

    let (handle, service) = unlocked_on_credentials(cx);
    cx.simulate_window_resize(handle, size(px(700.), px(390.)));
    let first = seed_credentials(&service, 1);
    seed_credentials(&service, 64);
    click(handle, "vault-refresh", cx);
    drain(cx);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(("vault-rename", 0usize), cx);
        window.render_frame(cx);
        assert!(window.try_find(("vault-rename", 12usize)).is_none());
        window.press("ctrl-a", cx);
        window.input("Still editing", cx);
        for _ in 0..12 {
            window.scroll(
                "vault-credential-results",
                ScrollDelta::Pixels(point(px(0.), px(-110.))),
                cx,
            );
        }
        assert!((12usize..65).any(|index| window.try_find(("vault-rename", index)).is_some()));
        window.input(" after scrolling", cx);
        window.press("enter", cx);
    })
    .unwrap();
    drain(cx);
    let renamed = listed(&service)
        .into_iter()
        .find(|record| record.id == first)
        .unwrap();
    assert_eq!(renamed.label, "Still editing after scrolling");
}

#[gpui_kit::test]
#[ignore = "manual large credentials performance measurement"]
fn measure_search_in_large_credentials_tab(cx: &mut TestAppContext) {
    use std::{io::Write as _, time::Instant};

    let (handle, service) = unlocked_on_credentials(cx);
    seed_credentials(&service, 512);
    click(handle, "vault-refresh", cx);
    drain(cx);
    click(handle, "vault-search", cx);
    let start = Instant::now();
    for letter in "synthetic".chars() {
        cx.simulate_input(handle, letter.encode_utf8(&mut [0; 4]));
        cx.update_window(handle, |_, window, cx| window.render_frame(cx))
            .unwrap();
    }
    let elapsed = start.elapsed();
    cx.update_window(handle, |_, window, _| {
        assert!(window.try_find(("vault-rename", 1usize)).is_some());
    })
    .unwrap();
    type_field(handle, "vault-search", "ops@lab-0511.example:2222", cx);
    drain(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("vault-rename", 0usize)).is_some());
        assert!(window.try_find(("vault-rename", 1usize)).is_none());
    })
    .unwrap();
    writeln!(
        std::io::stdout().lock(),
        "512 credentials, 9 rendered query edits: {elapsed:.2?}"
    )
    .unwrap();
}

fn toggle_reveal(handle: gpui_kit::AnyWindowHandle, index: usize, cx: &mut TestAppContext) {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(("vault-reveal-password", index), cx);
    })
    .unwrap();
    drain(cx);
}

fn revealed(handle: gpui_kit::AnyWindowHandle, index: usize, cx: &mut TestAppContext) -> bool {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window
            .try_find(("vault-revealed-password", index))
            .is_some_and(|row| row.visible())
    })
    .unwrap()
}

#[gpui_kit::test]
fn only_the_explicitly_selected_password_is_revealed_and_private_keys_have_no_eye(
    cx: &mut TestAppContext,
) {
    let (handle, service) = unlocked_on_credentials(cx);
    seed_credentials(&service, 2);
    block_on(service.put(
        None,
        "SSH key".into(),
        CredentialBinding::PrivateKey {
            public_key: "ssh-ed25519 synthetic".into(),
        },
        Secret::new("synthetic test key"),
    ))
    .unwrap();
    click(handle, "vault-refresh", cx);
    drain(cx);
    assert!(!revealed(handle, 0, cx));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("vault-rename", 2usize)).is_some());
        assert!(window.try_find(("vault-reveal-password", 2usize)).is_none());
    })
    .unwrap();
    toggle_reveal(handle, 0, cx);
    assert!(revealed(handle, 0, cx));
    toggle_reveal(handle, 1, cx);
    assert!(!revealed(handle, 0, cx));
    assert!(revealed(handle, 1, cx));
    toggle_reveal(handle, 1, cx);
    assert!(!revealed(handle, 1, cx));
}

#[gpui_kit::test]
fn a_revealed_password_is_forgotten_on_search_tab_change_or_page_deactivation(
    cx: &mut TestAppContext,
) {
    let (handle, view, service) = setup(cx);
    block_on(service.create(Secret::new("master password"))).unwrap();
    seed_credentials(&service, 1);
    drain(cx);
    tab(handle, 1, cx);
    toggle_reveal(handle, 0, cx);
    assert!(revealed(handle, 0, cx));
    type_field(handle, "vault-search", "synthetic", cx);
    assert!(!revealed(handle, 0, cx));
    toggle_reveal(handle, 0, cx);
    assert!(revealed(handle, 0, cx));
    tab(handle, 0, cx);
    tab(handle, 1, cx);
    assert!(!revealed(handle, 0, cx));
    toggle_reveal(handle, 0, cx);
    assert!(revealed(handle, 0, cx));
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |view, cx| SettingsPage::on_deactivate(view, window, cx));
    })
    .unwrap();
    assert!(!revealed(handle, 0, cx));
    assert!(service.is_unlocked());
}

#[gpui_kit::test]
fn a_pending_reveal_cannot_reappear_after_hiding_or_locking_and_unlocking(cx: &mut TestAppContext) {
    use nocterm_vault::testing::{Gate, VaultOperation};
    let (handle, service) = unlocked_on_credentials(cx);
    seed_credentials(&service, 1);
    click(handle, "vault-refresh", cx);
    drain(cx);
    let gate = Gate::pending();
    service.hold_next(VaultOperation::RevealPassword, gate.clone());
    toggle_reveal(handle, 0, cx);
    assert!(!revealed(handle, 0, cx));
    toggle_reveal(handle, 0, cx);
    gate.release();
    drain(cx);
    assert!(!revealed(handle, 0, cx));
    let gate = Gate::pending();
    service.hold_next(VaultOperation::RevealPassword, gate.clone());
    toggle_reveal(handle, 0, cx);
    service.lock();
    block_on(service.unlock(Secret::new("master password"))).unwrap();
    gate.release();
    drain(cx);
    assert!(!revealed(handle, 0, cx));
    toggle_reveal(handle, 0, cx);
    assert!(revealed(handle, 0, cx));
    service.lock();
    drain(cx);
    assert!(!revealed(handle, 0, cx));
}
