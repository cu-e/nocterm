//! Native path fields use the original computer or an already connected profile.
use super::*;
use crate::{
    PreparedConnections,
    test_support::{direct_spec, profile, workspace_over},
};
use futures::FutureExt as _;
use gpui_kit::AnyWindowHandle;
use nocterm_connections_model::{draft::EditorDefaults, jump_route::JumpHostEntry};
use nocterm_explorer::testing::MemoryDirectoryReaders;
use nocterm_session::{DirEntry, EntryKind, testing::InMemoryFs};
use nocterm_ssh_keys::testing::MemoryVaultSshKeys;
use nocterm_workspace::test_support::SessionProbe;
use std::sync::Arc;

fn prepared(local: Arc<InMemoryFs>) -> PreparedConnections {
    PreparedConnections::memory_with_keys(
        EditorDefaults {
            user: Some("tester".into()),
            home: None,
        },
        Arc::new(MemoryVaultSshKeys::default()),
    )
    .with_directory_readers(Arc::new(MemoryDirectoryReaders::new(local)))
}

fn step(
    handle: AnyWindowHandle,
    cx: &mut TestAppContext,
    action: impl FnOnce(&mut Window, &mut App),
) {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        action(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

#[cfg(unix)]
#[gpui_kit::test]
fn tab_completes_local_key_files_for_sign_in_and_import_without_submitting(
    cx: &mut TestAppContext,
) {
    let local = Arc::new(InMemoryFs::default());
    local.seed_native_directory(Path::new("/keys")).unwrap();
    local
        .seed_native_file(Path::new("/keys/id_ed25519"), b"fixture".to_vec())
        .unwrap();
    let (handle, workspace, opened, installed) = workspace_over(cx, prepared(local));
    cx.simulate_window_resize(handle, gpui_kit::size(px(960.), px(900.)));
    step(handle, cx, |window, cx| {
        nocterm_ui::directory::install_bindings(cx);
        open_editor(installed.clone(), None, workspace.downgrade(), window, cx);
        window.render_frame(cx);
        window.input("keys.test", cx);
        window.click("editor-section-authentication", cx);
    });
    for method in ["auth-key", "auth-vault-key"] {
        step(handle, cx, |window, cx| window.click(method, cx));
        step(handle, cx, |window, cx| {
            window.click("editor-field-Private key", cx);
            window.press("ctrl-a", cx);
            window.input("/keys/id_", cx);
            window.press("tab", cx);
        });
        step(handle, cx, |window, cx| {
            assert_eq!(
                window.find(("path-suggestion", 0usize)).label(),
                Some("id_ed25519")
            );
            window.press("enter", cx);
        });
        step(handle, cx, |window, _| {
            let input = window.find("editor-field-Private key");
            assert_eq!(input.value(), Some("/keys/id_ed25519"));
            assert_eq!(input.focused(), Some(true));
            assert!(window.try_find(("path-suggestion", 0usize)).is_none());
        });
    }
    assert!(opened.borrow().is_empty());
    assert_eq!(
        cx.read(|cx| installed.connections().read(cx).profiles(cx).iter().count()),
        0
    );
}

#[gpui_kit::test]
fn launch_completion_rejects_another_route_and_drops_the_popup_when_disconnected(
    cx: &mut TestAppContext,
) {
    let (handle, workspace, opened, installed) = workspace_over(cx, prepared(Arc::default()));
    cx.simulate_window_resize(handle, gpui_kit::size(px(960.), px(900.)));
    let saved = profile("destination");
    let wrong = Arc::new(InMemoryFs::default());
    let remote = Arc::new(InMemoryFs::default());
    wrong.script_listings();
    remote.script_listings();
    let session = cx
        .update_window(handle, |_, window, cx| {
            nocterm_ui::directory::install_bindings(cx);
            // The native field issues its Focus event only in an active window.
            window.activate_window();
            installed.connections().update(cx, |connections, cx| {
                connections
                    .save_profile(saved.clone(), cx)
                    .now_or_never()
                    .unwrap()
                    .unwrap();
            });
            workspace.update(cx, |workspace, cx| {
                let mut other = saved.clone();
                other
                    .jump_hosts
                    .push(JumpHostEntry::Address(Target::new("root", "jump.test", 22)));
                let alternate =
                    SessionProbe::with_fs(direct_spec(&other), true, Some(wrong.clone()), cx);
                workspace.add_item(alternate, window, cx);
                let session =
                    SessionProbe::with_fs(direct_spec(&saved), true, Some(remote.clone()), cx);
                workspace.add_item(session.clone(), window, cx);
                session
            })
        })
        .unwrap();
    cx.run_until_parked();
    step(handle, cx, |window, cx| {
        open_editor(installed, Some(saved), workspace.downgrade(), window, cx);
    });
    step(handle, cx, |window, cx| {
        window.click("editor-field-Starting directory", cx)
    });
    step(handle, cx, |window, cx| {
        window.input("/srv/pr", cx);
        window.press("tab", cx);
    });
    assert!(!wrong.has_pending_listings());
    let listing = remote
        .take_pending_listing()
        .expect("the matching server is queried");
    assert_eq!(listing.path(), "/srv/");
    listing
        .send(Ok(vec![DirEntry {
            name: "project".into(),
            kind: EntryKind::Directory,
            is_symlink: false,
            size: None,
        }]))
        .unwrap();
    cx.run_until_parked();
    step(handle, cx, |window, cx| {
        assert_eq!(
            window.find(("path-suggestion", 0usize)).label(),
            Some("project")
        );
        session.update(cx, |session, cx| session.set_connected(false, cx).unwrap());
    });
    step(handle, cx, |window, cx| {
        assert!(window.try_find(("path-suggestion", 0usize)).is_none());
        window.press("tab", cx);
    });
    assert!(!wrong.has_pending_listings());
    assert!(!remote.has_pending_listings());
    assert!(opened.borrow().is_empty());
}
