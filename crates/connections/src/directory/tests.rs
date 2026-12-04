use gpui_kit::{
    AppContext as _, Context, ImageSource, IntoElement, ParentElement, Render, Styled, Window, div,
    img, px, test::TestWindowExt as _,
};
use nocterm_session::{Auth, Target};

use super::*;
use nocterm_connections_model::profiles::{ProfileId, Recent};

fn profile(name: &str) -> Profile {
    Profile {
        description: String::new(),
        notes: String::new(),
        options: Default::default(),
        id: nocterm_connections_model::test_support::profile_id_for(name),
        name: name.into(),
        target: Target::new("root", "192.0.2.1", 22),
        auth: Auth::Auto,
        group: None,
        credential: None,
        launch: None,
        icon: None,
        icon_color: None,
        country: None,
        jump_hosts: Vec::new(),
    }
}

fn recent(profile: Option<ProfileId>) -> Recent {
    Recent {
        options: Default::default(),
        target: Target::new("root", "old-address.example", 22),
        auth: Auth::Auto,
        profile,
        last_used: 1,
        credential: None,
        launch: None,
    }
}

#[test]
fn recent_profiles_use_current_saved_metadata_in_mru_order() {
    let mut first = profile("Original name");
    let second = profile("Second");
    let removed = profile("Removed");
    let mut profiles = Profiles::default();
    profiles.upsert(first.clone());
    profiles.upsert(second.clone());
    let mut recents = Recents::default();
    recents.record(recent(Some(first.id)));
    recents.record(recent(Some(second.id)));
    recents.record(recent(None));
    recents.record(recent(Some(removed.id)));

    first.name = "Renamed server".into();
    first.target.host = "current-address.example".into();
    first.icon = Some("ubuntu".into());
    first.country = Some("us".into());
    profiles.upsert(first.clone());
    let result: Vec<_> = recent_profiles(&profiles, &recents).collect();
    assert_eq!(result, vec![&second, &first]);
}

#[test]
fn recent_profiles_deduplicate_ids_from_hand_edited_recents() {
    let first = profile("First");
    let second = profile("Second");
    let mut profiles = Profiles::default();
    profiles.upsert(first.clone());
    profiles.upsert(second.clone());
    let duplicate = recent(Some(second.id));
    let row = toml::to_string(&duplicate).unwrap();
    let recents: Recents =
        toml::from_str(&format!("[[recent]]\n{row}\n[[recent]]\n{row}")).unwrap();
    assert_eq!(
        recent_profiles(&profiles, &recents).collect::<Vec<_>>(),
        vec![&second]
    );
}

#[gpui_kit::test]
async fn empty_center_reconnect_uses_normal_directory_and_current_profile(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (handle, workspace, opened, installed) = crate::test_support::workspace(cx);
    cx.update_window(handle, |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            crate::register(&installed, workspace, window, cx).unwrap();
        });
    })
    .unwrap();
    let mut server = profile("Saved name");
    server.description = "Shared server context".into();
    server.notes = "Human-only marker".into();
    let connections = installed.connections().clone();
    connections
        .update(cx, |connections, cx| {
            connections.save_profile(server.clone(), cx)
        })
        .await
        .unwrap();
    connections.update(cx, |connections, cx| {
        crate::session_intents::record_use(
            connections,
            &crate::test_support::direct_spec(&server),
            Some(server.id),
            cx,
        )
    });
    server.name = "Current name".into();
    server.target.host = "203.0.113.9".into();
    server.icon = Some("ubuntu".into());
    connections
        .update(cx, |connections, cx| {
            connections.save_profile(server.clone(), cx)
        })
        .await
        .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        let expected = Directory::new(installed.clone()).connections(cx);
        let recent = Directory::new(installed.clone()).recent_connections(cx);
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].id, expected[0].id);
        assert_eq!(recent[0].name, "Current name");
        assert_eq!(expected[0].description, "Shared server context");
        assert_eq!(recent[0].description, "Shared server context");
        assert!(!format!("{:?}", expected[0]).contains("Human-only marker"));
        assert_eq!(recent[0].target.host, "203.0.113.9");
        assert!(recent[0].icon.is_some());
        window.render_frame(cx);
        let row = gpui_kit::SharedString::from(format!("empty-recent-{}", server.id));
        assert_eq!(window.find(row.clone()).label(), Some("Current name"));
        window.click(row, cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(
        &*opened.borrow(),
        &[crate::test_support::direct_spec(&server)]
    );
}

struct FlagPreviews([ImageSource; 2]);

impl Render for FlagPreviews {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(
            self.0
                .iter()
                .cloned()
                .map(|source| img(source).w(px(16.)).h(px(11.))),
        )
    }
}

#[gpui_kit::test]
async fn recent_flags_follow_detection_setting_and_keep_manually_chosen_country(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (_, _, _, installed) = crate::test_support::workspace(cx);
    let detected = profile("Detected country");
    let mut chosen = profile("Chosen country");
    chosen.country = Some("de".into());
    let connections = installed.connections().clone();
    for server in [&detected, &chosen] {
        connections
            .update(cx, |connections, cx| {
                connections.save_profile(server.clone(), cx)
            })
            .await
            .unwrap();
        connections.update(cx, |connections, cx| {
            crate::session_intents::record_use(
                connections,
                &crate::test_support::direct_spec(server),
                Some(server.id),
                cx,
            )
        });
    }
    // Supply persisted observations and an injected flag, without native flag I/O.
    let known: nocterm_connections_model::facts::Known =
        toml::from_str(&format!("[server.\"{}\"]\ncountry = \"de\"\n", detected.id)).unwrap();
    let observations = std::sync::Arc::new(
        nocterm_connections_model::test_support::ScriptedObservations::default(),
    );
    observations.flag_next(Ok(Some(
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="8"><path fill="red" d="M0 0h12v8H0z"/></svg>"#.to_vec(),
    )));
    let observations = crate::ObservationDeps::new(
        observations.clone(),
        observations.clone(),
        observations,
        false,
        std::sync::Arc::new(nocterm_connections_model::os_observation::OfflineOsDetector),
    );
    let installed = cx.update(|cx| {
        let profiles = connections.read(cx).profiles(cx).clone();
        let recents = connections.read(cx).recents(cx).clone();
        crate::test_support::install_owners(
            crate::Connections::with_documents(profiles, recents),
            crate::FactsPrepared::new(
                known,
                std::sync::Arc::new(|_| Box::pin(async { Ok(()) })),
                observations,
            ),
            installed.settings().clone(),
            cx,
        )
    });
    cx.run_until_parked();
    for enabled in [true, false, true] {
        cx.update(|cx| {
            installed
                .settings()
                .update::<nocterm_ui::AppearanceSettings>(cx, move |appearance| {
                    appearance.detect_server_country = enabled
                })
        })
        .await
        .unwrap();
        assert_recent_flags_match_directory(&installed, chosen.id, enabled, cx);
    }
}

fn assert_recent_flags_match_directory(
    installed: &Installed,
    chosen: ProfileId,
    enabled: bool,
    cx: &mut gpui_kit::TestAppContext,
) {
    let flag_pairs = cx.update(|cx| {
        let normal = Directory::new(installed.clone()).connections(cx);
        let recent = Directory::new(installed.clone()).recent_connections(cx);
        assert_eq!(recent.len(), 2);
        recent
            .into_iter()
            .filter_map(|server| {
                let expected = normal.iter().find(|entry| entry.id == server.id).unwrap();
                assert_eq!(server.flag.is_some(), expected.flag.is_some());
                assert_eq!(
                    server.flag.is_some(),
                    server.id == chosen.to_string() || enabled
                );
                server.flag.zip(expected.flag.clone())
            })
            .collect::<Vec<_>>()
    });
    for (recent, normal) in flag_pairs {
        let (recent, recent_raster) = crate::test_support::capture_raster(&recent);
        let (normal, normal_raster) = crate::test_support::capture_raster(&normal);
        let (_, window) = cx.add_window_view(|_, _| FlagPreviews([recent, normal]));
        window.update(|window, cx| window.draw(cx).clear(cx));
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
        let recent = recent_raster
            .take()
            .expect("expected the recent server flag");
        let normal = normal_raster
            .take()
            .expect("expected the directory server flag");
        assert_eq!(recent.id, normal.id);
    }
}

#[gpui_kit::test]
async fn distinct_installations_keep_profiles_facts_and_credential_association_isolated(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (_, _, _, first) = crate::test_support::workspace(cx);
    let (_, _, _, second) = crate::test_support::workspace(cx);
    let first_profile = profile("First installation");
    let second_profile = profile("Second installation");
    for (installed, server) in [(&first, &first_profile), (&second, &second_profile)] {
        installed
            .connections()
            .update(cx, |connections, cx| {
                connections.save_profile(server.clone(), cx)
            })
            .await
            .unwrap();
    }
    let credential_owner = first.connections().clone();
    let credential = nocterm_session::CredentialId::from_bytes([7; 16]);
    credential_owner
        .update(cx, |connections, cx| {
            connections.associate_credential(
                nocterm_connections_model::credential_scope::CredentialScope::direct(
                    first_profile.target.clone(),
                    first_profile.auth.clone(),
                ),
                credential,
                cx,
            )
        })
        .await
        .unwrap();
    cx.read(|cx| {
        let left = Directory::new(first.clone()).connections(cx);
        let right = Directory::new(second.clone()).connections(cx);
        assert_eq!(
            left.iter().map(|row| row.name.as_ref()).collect::<Vec<_>>(),
            ["First installation"]
        );
        assert_eq!(
            right
                .iter()
                .map(|row| row.name.as_ref())
                .collect::<Vec<_>>(),
            ["Second installation"]
        );
        assert_eq!(
            credential_owner
                .read(cx)
                .profiles(cx)
                .get(first_profile.id)
                .unwrap()
                .credential,
            Some(credential)
        );
        assert_eq!(
            second
                .connections()
                .read(cx)
                .profiles(cx)
                .get(second_profile.id)
                .unwrap()
                .credential,
            None
        );
    });
    cx.update(|cx| {
        first.facts().update(cx, |facts, cx| {
            facts
                .request_flag(
                    nocterm_connections_model::observation::CountryCode::new("de").unwrap(),
                    cx,
                )
                .unwrap()
        })
    });
    cx.run_until_parked();
    assert!(cx.read(|cx| first.flag("de", cx).is_some()));
    assert!(cx.read(|cx| second.flag("de", cx).is_none()));
}

#[gpui_kit::test]
async fn a_second_workspace_keeps_shared_installation_after_first_window_closes(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (first_window, first_workspace, _, installed) = crate::test_support::workspace(cx);
    let (second_window, second_workspace, _, _other_installation) =
        crate::test_support::workspace(cx);
    for (handle, workspace) in [
        (first_window, &first_workspace),
        (second_window, &second_workspace),
    ] {
        cx.update_window(handle, |_, window, cx| {
            workspace.update(cx, |workspace, cx| {
                crate::register(&installed, workspace, window, cx).unwrap();
            })
        })
        .unwrap();
    }
    let first_weak = first_workspace.downgrade();
    drop(first_workspace);
    cx.update_window(first_window, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    assert!(first_weak.upgrade().is_none());
    let server = profile("Surviving installation");
    installed
        .connections()
        .update(cx, |connections, cx| {
            connections.save_profile(server.clone(), cx)
        })
        .await
        .unwrap();
    let directory =
        second_workspace.read_with(cx, |workspace, _| workspace.connection_directory().unwrap());
    cx.read(|cx| {
        assert_eq!(directory.connections(cx).len(), 1);
        assert_eq!(directory.connections(cx)[0].name, "Surviving installation");
    });
    cx.update_window(second_window, |_, window, cx| window.render_frame(cx))
        .unwrap();
}

#[gpui_kit::test]
async fn a_directory_uses_its_retained_settings_after_another_installation_is_created(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (_, _, _, first) = crate::test_support::workspace(cx);
    let (_, _, _, second) = crate::test_support::workspace(cx);
    let changed = cx.update(|cx| {
        first
            .settings()
            .update::<nocterm_ui::AppearanceSettings>(cx, |appearance| {
                appearance.detect_server_country = false
            })
    });
    changed.await.unwrap();
    cx.read(|cx| {
        assert!(!first.detecting_country(cx));
        assert!(second.detecting_country(cx));
    });
}

#[gpui_kit::test]
async fn directory_background_attempt_does_not_record_foreground_recent_use(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (handle, workspace, opened, installed) = crate::test_support::workspace(cx);
    let server = profile("Background route");
    installed
        .connections()
        .update(cx, |connections, cx| {
            connections.save_profile(server.clone(), cx)
        })
        .await
        .unwrap();
    let directory = Directory::new(installed.clone());
    cx.update_window(handle, |_, window, cx| {
        // This fixture overrides foreground opening only. The background factory
        // returns None, but the directory must still never record this attempt.
        assert!(
            directory
                .open_background(&server.id.to_string(), &workspace.downgrade(), window, cx)
                .is_none()
        );
        assert_eq!(
            installed.connections().read(cx).recents(cx).iter().count(),
            0
        );
        assert!(directory.open(&server.id.to_string(), &workspace.downgrade(), window, cx));
        assert_eq!(
            installed.connections().read(cx).recents(cx).iter().count(),
            1
        );
    })
    .unwrap();
    assert_eq!(opened.borrow().len(), 1);
}

fn via(bastion: &Profile, name: &str) -> Profile {
    let mut inner = profile(name);
    inner.jump_hosts =
        vec![nocterm_connections_model::jump_route::JumpHostEntry::Profile(bastion.id)];
    inner
}

#[gpui_kit::test]
async fn opening_a_connection_with_a_jump_host_passes_the_resolved_route(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (handle, workspace, opened, installed) = crate::test_support::workspace(cx);
    let mut bastion = profile("Bastion");
    bastion.target = Target::new("ops", "bastion.example", 2222);
    bastion.auth = Auth::Password;
    let inner = via(&bastion, "Inner");
    let connections = installed.connections().clone();
    for saved in [&bastion, &inner] {
        connections
            .update(cx, |connections, cx| {
                connections.save_profile(saved.clone(), cx)
            })
            .await
            .unwrap();
    }
    cx.update_window(handle, |_, window, cx| {
        let directory = Directory::new(installed.clone());
        assert!(directory.open(&inner.id.to_string(), &workspace.downgrade(), window, cx));
    })
    .unwrap();
    let opened = opened.borrow();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].target, inner.target);
    assert_eq!(
        opened[0].jumps,
        [nocterm_session::ResolvedJump {
            host: nocterm_session::JumpHost {
                target: bastion.target.clone(),
                auth: Auth::Password,
            },
            credential: None,
        }]
    );
}

#[gpui_kit::test]
async fn a_connection_whose_jump_host_was_deleted_opens_nothing_and_says_why(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (handle, workspace, opened, installed) = crate::test_support::workspace(cx);
    let bastion = profile("Bastion");
    let inner = via(&bastion, "Inner");
    // The bastion is never saved, as if it had been deleted.
    installed
        .connections()
        .clone()
        .update(cx, |connections, cx| {
            connections.save_profile(inner.clone(), cx)
        })
        .await
        .unwrap();
    cx.update_window(handle, |_, window, cx| {
        let directory = Directory::new(installed.clone());
        let id = inner.id.to_string();
        assert!(!directory.open(&id, &workspace.downgrade(), window, cx));
        assert_eq!(
            directory.open_background(&id, &workspace.downgrade(), window, cx),
            None
        );
        assert_eq!(nocterm_ui::notice::count(window, cx), 1);
    })
    .unwrap();
    assert!(opened.borrow().is_empty());
}

async fn save_both(
    installed: &crate::Installed,
    bastion: &Profile,
    inner: &Profile,
    cx: &mut gpui_kit::TestAppContext,
) {
    for saved in [bastion, inner] {
        installed
            .connections()
            .clone()
            .update(cx, |connections, cx| {
                connections.save_profile(saved.clone(), cx)
            })
            .await
            .unwrap();
    }
}

#[gpui_kit::test]
async fn a_recent_of_a_saved_connection_reopens_through_its_current_jump_hosts(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (_handle, _workspace, _opened, installed) = crate::test_support::workspace(cx);
    let bastion = profile("Bastion");
    let inner = via(&bastion, "Inner");
    save_both(&installed, &bastion, &inner, cx).await;
    let spec = cx
        .read(|cx| crate::session_intents::spec_for_recent(&installed, &recent(Some(inner.id)), cx))
        .unwrap();
    assert_eq!(spec.target, inner.target);
    assert_eq!(spec.jumps.len(), 1);
    assert_eq!(spec.jumps[0].host.target, bastion.target);
}

#[gpui_kit::test]
async fn a_recent_whose_jump_host_was_deleted_cannot_be_reopened(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (_handle, _workspace, _opened, installed) = crate::test_support::workspace(cx);
    let bastion = profile("Bastion");
    let inner = via(&bastion, "Inner");
    save_both(&installed, &bastion, &inner, cx).await;
    installed
        .connections()
        .clone()
        .update(cx, |connections, cx| {
            connections.delete_profile(bastion.id, cx)
        })
        .await
        .unwrap();
    let result = cx.read(|cx| {
        crate::session_intents::spec_for_recent(&installed, &recent(Some(inner.id)), cx)
    });
    assert!(matches!(
        result,
        Err(nocterm_connections_model::jump_route::JumpRouteError::MissingProfile { .. })
    ));
}

#[gpui_kit::test]
async fn a_recent_of_a_deleted_direct_connection_reopens_to_its_stored_address(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (_handle, _workspace, _opened, installed) = crate::test_support::workspace(cx);
    let spec = cx
        .read(|cx| {
            crate::session_intents::spec_for_recent(
                &installed,
                &recent(Some(profile("Gone").id)),
                cx,
            )
        })
        .unwrap();
    assert!(spec.jumps.is_empty());
    assert_eq!(spec.target, recent(None).target);
}

#[gpui_kit::test]
async fn deleting_a_connection_with_jump_hosts_removes_its_recents(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (_handle, _workspace, _opened, installed) = crate::test_support::workspace(cx);
    let bastion = profile("Bastion");
    let inner = via(&bastion, "Inner");
    save_both(&installed, &bastion, &inner, cx).await;
    let connections = installed.connections().clone();
    connections.update(cx, |connections, cx| {
        connections.record_use(
            nocterm_connections_model::recents::RecentUse {
                options: Default::default(),
                target: inner.target.clone(),
                auth: inner.auth.clone(),
                profile: Some(inner.id),
                credential: None,
                launch: None,
            },
            cx,
        )
    });
    connections
        .update(cx, |connections, cx| {
            connections.delete_profile(inner.id, cx)
        })
        .await
        .unwrap();
    let remaining = cx.read(|cx| connections.read(cx).recents(cx).iter().count());
    assert_eq!(
        remaining, 0,
        "a plain destination would connect around the route"
    );
}
