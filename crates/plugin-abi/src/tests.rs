//! Behavior tests of the ABI types and codec.

use alloc::{collections::BTreeMap, format, string::String, vec, vec::Vec};

use nocterm_plugin_api::{
    ContributionContext, EffectOutcome, Event, HostError, Kind, LocalId, NodeKind, Observed,
    PluginIcon, Snapshot, SnapshotRef, Zone,
    capability::{
        clock::ClockNow,
        monitor::Usage,
        notifications::{NoticeTone, OwnNotice, OwnNotices},
        transfers::Counts,
        workspace::{WorkspaceKind, WorkspaceState},
    },
};
use nocterm_plugin_model::{SettingValue, SettingValues};

use crate::{
    ABI_VERSION, AbiError, Answer, Call, MAX_INPUT_BYTES, MAX_REPLY_BYTES, Reply, WireObserved,
    WireSnapshot, decode_call, decode_call_borrowing_storage, decode_reply, encode_call,
    encode_event_call, encode_event_call_borrowed, encode_render_call, encode_render_call_borrowed,
    encode_reply, pack, samples, unpack,
};

fn snapshot() -> Snapshot {
    let mut settings = SettingValues::default();
    settings.insert("on", SettingValue::Bool(true));
    settings.insert("mode", SettingValue::Choice("fast".into()));
    settings.insert("sets", SettingValue::Choices(vec!["a".into(), "b".into()]));
    settings.insert("count", SettingValue::Number(-3));
    settings.insert("city", SettingValue::Text("Oslo".into()));
    let mut observations = BTreeMap::new();
    observations.insert(
        "clock.now".into(),
        Ok(Observed::Clock(ClockNow {
            unix_minutes: 5,
            utc_offset_seconds: -3600,
        })),
    );
    observations.insert(
        "workspace.kind".into(),
        Ok(Observed::Workspace(WorkspaceState {
            kind: WorkspaceKind::Container,
            connected: false,
        })),
    );
    observations.insert(
        "monitor.usage".into(),
        Ok(Observed::Usage(Usage {
            cpu_percent: 1.5,
            memory_percent: 99.0,
        })),
    );
    observations.insert(
        "transfers.counts".into(),
        Ok(Observed::Counts(Counts {
            active: 1,
            failed: 0,
        })),
    );
    observations.insert(
        "notifications.own".into(),
        Ok(Observed::Notices(OwnNotices(vec![OwnNotice {
            tone: NoticeTone::Info,
            text: "x".into(),
        }]))),
    );
    observations.insert("future.cap".into(), Err(HostError::NotGranted));
    Snapshot {
        observations,
        settings,
        storage: BTreeMap::from([("k".into(), "v".into())]),
        context: ContributionContext {
            kind: Kind::Panel,
            zone: Zone::Center,
        },
        outcomes: vec![EffectOutcome {
            key: Some("a".into()),
            result: Err(HostError::Denied),
        }],
        terminal: None,
    }
}

#[test]
fn a_snapshot_survives_the_wire_with_every_observation_and_setting_kind() {
    let snapshot = snapshot();
    let wire = WireSnapshot::from(&snapshot);
    assert_eq!(wire.observations.len(), 6);
    assert_eq!(wire.settings.len(), 5);
    let bytes = encode_call(&Call::Render {
        local: LocalId::parse("bar").unwrap(),
        snapshot: wire,
    })
    .unwrap();
    let Call::Render { snapshot: back, .. } = decode_call(&bytes).unwrap() else {
        panic!("a render call stays a render call");
    };
    assert_eq!(Snapshot::from(back), snapshot);
}

#[test]
fn direct_snapshot_encoding_matches_all_owned_call_shapes() {
    let local = LocalId::parse("bar").unwrap();
    let event = Event::Activated {
        key: "start".into(),
    };
    let mut snapshot = snapshot();
    let storage = core::mem::take(&mut snapshot.storage);
    for terminal in [None, Some("terminal-42".into())] {
        snapshot.terminal = terminal;
        let input = SnapshotRef {
            storage: &storage,
            ..(&snapshot).into()
        };
        let owned = input.to_owned();
        let render = Call::render(local.clone(), &owned);
        assert_eq!(
            encode_render_call_borrowed(&local, input),
            encode_call(&render)
        );
        let event_call = Call::event(local.clone(), event.clone(), &owned);
        assert_eq!(
            encode_event_call_borrowed(&local, &event, input),
            encode_call(&event_call)
        );
    }
}

#[test]
fn borrowed_storage_reads_match_owned_calls_and_keep_the_last_duplicate() {
    let local = LocalId::parse("bar").unwrap();
    let event = Event::Activated {
        key: "start".into(),
    };
    let mut original = snapshot();
    for terminal in [None, Some("terminal-42".into())] {
        original.terminal = terminal;
        for mut call in [
            Call::render(local.clone(), &original),
            Call::event(local.clone(), event.clone(), &original),
        ] {
            let wire = match &mut call {
                Call::Render { snapshot, .. }
                | Call::Event { snapshot, .. }
                | Call::RenderTerminalBar { snapshot, .. }
                | Call::TerminalBarEvent { snapshot, .. } => snapshot,
            };
            wire.storage = vec![
                ("k".into(), "early".into()),
                ("a".into(), "два".into()),
                ("k".into(), "last".into()),
            ];
            let bytes = encode_call(&call).unwrap();
            let (name, event, mut owned) = decode_call(&bytes).unwrap().into_parts();
            let (borrowed_name, borrowed_event, context, storage) =
                decode_call_borrowing_storage(&bytes).unwrap();
            assert_eq!((borrowed_name, borrowed_event), (name, event));
            for (key, value) in core::mem::take(&mut owned.storage) {
                let stored = storage.get(&key).unwrap();
                assert_eq!(stored, value);
                assert!(bytes.as_ptr_range().contains(&stored.as_ptr()));
            }
            assert_eq!(storage.get("missing"), None);
            assert_eq!(context, owned);
        }
    }
}

#[test]
fn the_borrowed_decoder_refuses_the_same_invalid_size_tail_and_utf8() {
    let local = LocalId::parse("bar").unwrap();
    let mut original = snapshot();
    original.storage.insert("k".into(), "unique-value".into());
    let mut invalid = encode_render_call(&local, &original).unwrap();
    let mut trailing = invalid.clone();
    trailing.push(0);
    let index = invalid
        .windows("unique-value".len())
        .position(|bytes| bytes == b"unique-value")
        .unwrap();
    invalid[index] = 0xff;
    for bytes in [vec![0; MAX_INPUT_BYTES + 1], trailing, invalid] {
        assert_eq!(
            decode_call_borrowing_storage(&bytes).err().unwrap(),
            decode_call(&bytes).err().unwrap(),
        );
    }
}

#[test]
fn direct_snapshot_encoding_enforces_the_call_limit() {
    let local = LocalId::parse("face").unwrap();
    let mut snapshot = snapshot();
    snapshot.terminal = Some("terminal-42".into());
    snapshot
        .storage
        .insert("k".into(), "x".repeat(MAX_INPUT_BYTES));
    let error = Err(AbiError::TooLarge {
        max: MAX_INPUT_BYTES,
    });
    assert_eq!(encode_render_call(&local, &snapshot), error);
    assert_eq!(
        encode_event_call(
            &local,
            &Event::VisibilityChanged { visible: true },
            &snapshot
        ),
        error
    );
}

#[test]
fn an_http_event_fits_only_when_its_snapshot_and_body_fit_together() {
    let local = LocalId::parse("face").unwrap();
    let mut snapshot = snapshot();
    snapshot.terminal = Some("terminal-42".into());
    for item in 0..15 {
        snapshot
            .storage
            .insert(format!("item-{item}"), "x".repeat(4 * 1024));
    }
    let event = |bytes| Event::Response {
        key: "download".into(),
        status: 200,
        body: "x".repeat(bytes),
    };
    let starter = 128 * 1024;
    let overhead = encode_event_call(&local, &event(starter), &snapshot)
        .unwrap()
        .len()
        - starter;
    let limit = MAX_INPUT_BYTES - overhead;
    let fitting = event(limit);
    let encoded = encode_event_call(&local, &fitting, &snapshot).unwrap();
    assert_eq!(encoded.len(), MAX_INPUT_BYTES);
    assert_eq!(
        encoded,
        encode_call(&Call::event(local.clone(), fitting, &snapshot)).unwrap()
    );
    assert_eq!(
        encode_event_call(&local, &event(limit + 1), &snapshot),
        Err(AbiError::TooLarge {
            max: MAX_INPUT_BYTES,
        })
    );
}

#[test]
#[ignore = "release timing of accepted and oversized HTTP events"]
fn measure_encoding_http_response_limits() {
    use std::{hint::black_box, io::Write as _, time::Instant};

    let local = LocalId::parse("face").unwrap();
    let mut snapshot = snapshot();
    for item in 0..15 {
        snapshot
            .storage
            .insert(format!("item-{item}"), "x".repeat(4 * 1024));
    }
    for (case, size, accepted) in [
        ("small", 1024, true),
        ("fits with storage", 128 * 1024, true),
        ("requires more room for storage", 240 * 1024, false),
        ("body reaches the ABI limit", MAX_INPUT_BYTES, false),
        (
            "body expanded while decoding UTF-8",
            3 * MAX_INPUT_BYTES,
            false,
        ),
    ] {
        let event = Event::Response {
            key: "download".into(),
            status: 200,
            body: "x".repeat(size),
        };
        assert_eq!(
            encode_event_call(&local, &event, &snapshot).is_ok(),
            accepted
        );
        let mut samples = [0; 2_000];
        for sample in &mut samples {
            let start = Instant::now();
            let result = encode_event_call(&local, &event, &snapshot);
            *sample = start.elapsed().as_nanos();
            let _ = black_box(result);
        }
        samples.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "{case}, {size} body bytes: median={} ns, p95={} ns",
            samples[samples.len() / 2],
            samples[samples.len() * 95 / 100]
        )
        .unwrap();
    }
}

#[test]
#[ignore = "release timing fixture"]
fn encoding_snapshots_with_storage_reports_the_cost_of_a_complete_call() {
    use std::{hint::black_box, io::Write as _, time::Instant};

    let local = LocalId::parse("face").unwrap();
    for (entries, bytes) in [(0, 0), (16, 485), (128, 470), (512, 110)] {
        let mut snapshot = snapshot();
        for index in 0..entries {
            snapshot
                .storage
                .insert(alloc::format!("row-{index:04}"), "x".repeat(bytes));
        }
        let expected = encode_call(&Call::render(local.clone(), &snapshot)).unwrap();
        assert_eq!(encode_render_call(&local, &snapshot).unwrap(), expected);
        let mut elapsed = [0; 21];
        for sample in &mut elapsed {
            let start = Instant::now();
            for _ in 0..256 {
                black_box(encode_render_call(&local, black_box(&snapshot)).unwrap());
            }
            *sample = start.elapsed().as_nanos() / 256;
        }
        elapsed.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "{} wire bytes, median {} ns, p95 {} ns",
            expected.len(),
            elapsed[10],
            elapsed[19]
        )
        .unwrap();
    }
}

#[test]
#[ignore = "release timing fixture"]
fn measure_encoding_with_host_owned_or_borrowed_storage() {
    use std::{hint::black_box, io::Write as _, time::Instant};

    let local = LocalId::parse("face").unwrap();
    let fields = snapshot();
    for entries in [0, 128, 512] {
        let storage = (0..entries)
            .map(|index| (format!("sample-{index:04}"), "x".repeat(110)))
            .collect::<BTreeMap<_, _>>();
        let input = SnapshotRef {
            storage: &storage,
            ..(&fields).into()
        };
        let encode = |copy_storage| {
            let input = black_box(input);
            if copy_storage {
                let storage = input.storage.clone();
                encode_render_call_borrowed(
                    &local,
                    SnapshotRef {
                        storage: &storage,
                        ..input
                    },
                )
            } else {
                encode_render_call_borrowed(&local, input)
            }
            .unwrap()
        };
        assert_eq!(encode(true), encode(false));
        for copy_storage in [true, false, false, true] {
            let mut ns = [0; 21];
            for sample in &mut ns {
                let start = Instant::now();
                for _ in 0..256 {
                    black_box(encode(copy_storage));
                }
                *sample = start.elapsed().as_nanos() / 256;
            }
            ns.sort_unstable();
            writeln!(
                std::io::stdout().lock(),
                "entries={entries} copy_storage={copy_storage} p50_ns={} p95_ns={}",
                ns[10],
                ns[19]
            )
            .unwrap();
        }
    }
}

#[test]
#[ignore = "release timing fixture"]
fn decoding_calls_for_two_stored_keys_reports_the_owned_and_borrowed_cost() {
    use std::{hint::black_box, io::Write as _, time::Instant};

    let local = LocalId::parse("face").unwrap();
    for (entries, bytes) in [(0, 0), (128, 470), (512, 110)] {
        let mut snapshot = snapshot();
        for index in 0..entries {
            snapshot
                .storage
                .insert(alloc::format!("row-{index:04}"), "x".repeat(bytes));
        }
        let input = encode_render_call(&local, &snapshot).unwrap();
        let owned = || {
            let (_, _, snapshot) = decode_call(black_box(&input)).unwrap().into_parts();
            black_box(snapshot.storage.get("k"));
            black_box(snapshot.storage.get("row-0000"));
        };
        let borrowed = || {
            let (_, _, _, storage) = decode_call_borrowing_storage(black_box(&input)).unwrap();
            black_box(storage.get("k"));
            black_box(storage.get("row-0000"));
        };
        assert_eq!(
            decode_call_borrowing_storage(&input).unwrap().3.get("k"),
            Some("v")
        );
        assert_eq!(
            decode_call_borrowing_storage(&input)
                .unwrap()
                .3
                .get("row-0000"),
            snapshot.storage.get("row-0000").map(String::as_str),
        );
        let mut timings = [Vec::with_capacity(21), Vec::with_capacity(21)];
        let runners: [&dyn Fn(); 2] = [&owned, &borrowed];
        for sample in 0..21 {
            for lane in if sample % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..256 {
                    runners[lane]();
                }
                timings[lane].push(start.elapsed().as_nanos() / 256);
            }
        }
        for lane in &mut timings {
            lane.sort_unstable();
        }
        writeln!(
            std::io::stdout().lock(),
            "{entries} extra entries, {} wire bytes, owned median/p95 {}/{} ns, borrowed {}/{} ns",
            input.len(),
            timings[0][10],
            timings[0][19],
            timings[1][10],
            timings[1][19]
        )
        .unwrap();
    }
}

#[test]
fn every_sample_decodes_and_encodes_to_the_same_bytes() {
    let all = samples();
    assert!(all.len() >= 10);
    for sample in &all {
        let again = match decode_call(&sample.bytes) {
            Ok(call) => encode_call(&call),
            Err(_) => encode_reply(&decode_reply(&sample.bytes).expect(sample.name)),
        };
        assert_eq!(again.as_ref(), Ok(&sample.bytes), "{}", sample.name);
    }
}

#[test]
fn sample_names_are_unique_and_the_bytes_are_stable_between_runs() {
    let first = samples();
    let second = samples();
    assert_eq!(first, second);
    let mut names: Vec<_> = first.iter().map(|s| s.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), first.len());
}

#[test]
fn the_samples_pin_every_icon_workspace_kind_and_zone() {
    let all = samples();
    assert_eq!(
        all.len(),
        13 + Zone::ALL.len() + 21,
        "append a sample, never drop one"
    );
    let bytes = |name: &str| {
        &all.iter()
            .find(|sample| sample.name == name)
            .expect(name)
            .bytes
    };

    let Answer::View(view) = decode_reply(bytes("reply-view-icons")).unwrap().answer else {
        panic!("the icon sample is a view");
    };
    let icons: Vec<_> = view
        .nodes
        .iter()
        .filter_map(|node| match node.kind {
            NodeKind::Icon(icon) => Some(icon),
            _ => None,
        })
        .collect();
    assert_eq!(icons, PluginIcon::ALL.map(nocterm_plugin_api::Glyph::from));

    let Call::Render { snapshot, .. } = decode_call(bytes("call-render-workspace-kinds")).unwrap()
    else {
        panic!("the workspace sample is a render call");
    };
    let kinds: Vec<_> = snapshot
        .observations
        .into_iter()
        .filter_map(|(_, observed)| match observed {
            Ok(WireObserved::Workspace(state)) => Some(state.kind),
            _ => None,
        })
        .collect();
    assert_eq!(kinds, WorkspaceKind::ALL);

    let zones: Vec<_> = all
        .iter()
        .filter(|sample| sample.name.starts_with("call-render-zone-"))
        .map(|sample| {
            decode_call(&sample.bytes)
                .unwrap()
                .into_parts()
                .2
                .context
                .zone
        })
        .collect();
    assert_eq!(zones, Zone::ALL);
}

#[test]
fn the_largest_snapshot_the_host_can_build_fits_the_input_bound_with_room_to_spare() {
    use nocterm_plugin_api::capability::storage::{MAX_KEY, MAX_TOTAL, MAX_VALUE};
    let entries = MAX_TOTAL / MAX_VALUE;
    let wire = WireSnapshot {
        observations: vec![(
            "notifications.own".into(),
            Ok(WireObserved::Notices(OwnNotices(
                (0..3)
                    .map(|_| OwnNotice {
                        tone: NoticeTone::Caution,
                        text: "\u{1f600}".repeat(200),
                    })
                    .collect(),
            ))),
        )],
        // The host caps the setting values of a plugin at 4 KiB.
        settings: vec![(
            "city".into(),
            crate::WireSetting::Text("x".repeat(4 * 1024)),
        )],
        storage: (0..entries)
            .map(|index| (alloc::format!("{index:0>MAX_KEY$}"), "v".repeat(MAX_VALUE)))
            .collect(),
        context: ContributionContext {
            kind: Kind::Panel,
            zone: Zone::Left,
        },
        outcomes: (0..32)
            .map(|_| EffectOutcome {
                key: Some("k".repeat(32)),
                result: Err(HostError::RateLimited {
                    retry_after_ms: u32::MAX,
                }),
            })
            .collect(),
    };
    let bytes = encode_call(&Call::Render {
        local: LocalId::parse("bar").unwrap(),
        snapshot: wire,
    })
    .expect("the worst case fits");
    assert!(bytes.len() * 2 < MAX_INPUT_BYTES, "{} bytes", bytes.len());
}

#[test]
fn a_reply_carries_its_answer_and_log() {
    let reply = Reply {
        answer: Answer::Effects(Default::default()),
        log: vec![String::from("hello")],
    };
    let bytes = encode_reply(&reply).unwrap();
    assert_eq!(decode_reply(&bytes), Ok(reply));
}

#[test]
fn bytes_that_are_not_a_value_or_have_a_tail_are_refused() {
    assert!(matches!(decode_reply(&[]), Err(AbiError::Decode(_))));
    assert!(matches!(
        decode_call(&[0xff, 0xff, 0xff]),
        Err(AbiError::Decode(_))
    ));
    let reply = Reply {
        answer: Answer::Effects(Default::default()),
        log: Vec::new(),
    };
    let mut bytes = encode_reply(&reply).unwrap();
    bytes.push(0);
    assert_eq!(decode_reply(&bytes), Err(AbiError::Trailing));
}

#[test]
fn the_bounds_apply_before_decoding_and_after_encoding() {
    let big = vec![0u8; MAX_INPUT_BYTES + 1];
    assert_eq!(
        decode_call(&big),
        Err(AbiError::TooLarge {
            max: MAX_INPUT_BYTES
        })
    );
    let big = vec![0u8; MAX_REPLY_BYTES + 1];
    assert_eq!(
        decode_reply(&big),
        Err(AbiError::TooLarge {
            max: MAX_REPLY_BYTES
        })
    );
    let call = Call::Render {
        local: LocalId::parse("bar").unwrap(),
        snapshot: WireSnapshot {
            storage: vec![("k".into(), "v".repeat(MAX_INPUT_BYTES))],
            ..WireSnapshot::from(&Snapshot::new(ContributionContext {
                kind: Kind::Widget,
                zone: Zone::Left,
            }))
        },
    };
    assert_eq!(
        encode_call(&call),
        Err(AbiError::TooLarge {
            max: MAX_INPUT_BYTES
        })
    );
    let reply = Reply {
        answer: Answer::Effects(Default::default()),
        log: vec!["x".repeat(MAX_REPLY_BYTES)],
    };
    assert_eq!(
        encode_reply(&reply),
        Err(AbiError::TooLarge {
            max: MAX_REPLY_BYTES
        })
    );
}

#[test]
fn a_decode_error_keeps_the_codec_cause() {
    use core::error::Error as _;
    let error = decode_reply(&[]).unwrap_err();
    assert!(error.source().is_some());
}

#[test]
fn a_pointer_and_a_length_pack_into_one_value_and_back() {
    for (ptr, len) in [(0, 0), (1, 2), (u32::MAX, 0), (0, u32::MAX), (65536, 4096)] {
        assert_eq!(unpack(pack(ptr, len)), (ptr, len));
    }
    assert_eq!(ABI_VERSION, 1);
}

#[test]
fn a_bar_call_names_its_terminal_and_any_other_call_none() {
    let local = LocalId::parse("panel").unwrap();
    let mut snapshot = Snapshot::new(ContributionContext {
        kind: Kind::Toolbar,
        zone: Zone::Center,
    });
    let plain = Call::render(local.clone(), &snapshot);
    assert!(matches!(plain, Call::Render { .. }));
    assert_eq!(plain.into_parts().2.terminal, None);
    snapshot.terminal = Some("srv".into());
    let drawn =
        decode_call(&encode_call(&Call::render(local.clone(), &snapshot)).unwrap()).unwrap();
    assert!(matches!(drawn, Call::RenderTerminalBar { .. }));
    let (_, event, back) = drawn.into_parts();
    assert_eq!((event, back.terminal.as_deref()), (None, Some("srv")));
    let used = Event::Activated {
        key: "restart".into(),
    };
    let (_, event, back) = Call::event(local, used.clone(), &snapshot).into_parts();
    assert_eq!((event, back), (Some(used), snapshot));
}
