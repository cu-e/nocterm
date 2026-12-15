use futures::channel::oneshot;
use nocterm_ai::model::content::Content;
use nocterm_ai::model::session::{SessionUpdate, StopReason, TurnActivity};
use nocterm_hub_proto::v2::{self, chat_item::Body};

use super::{ChatState, Output, Pictures};

fn item(seq: u64, run: &str, body: Body) -> v2::ChatItem {
    v2::ChatItem {
        seq,
        at_ms: 0,
        run_id: run.into(),
        body: Some(body),
    }
}

fn user(seq: u64, client_message: &str, text: &str) -> v2::ChatItem {
    item(
        seq,
        "",
        Body::User(v2::UserMessage {
            text: text.into(),
            client_message_id: client_message.into(),
            ..Default::default()
        }),
    )
}

fn ended(seq: u64, run: &str, status: v2::RunStatus) -> v2::ChatItem {
    item(
        seq,
        run,
        Body::RunEnded(v2::RunEnded {
            status: status.into(),
            ..Default::default()
        }),
    )
}

fn text(seq: u64, run: &str, text: &str) -> v2::ChatItem {
    item(seq, run, Body::Agent(v2::AgentText { text: text.into() }))
}

fn draft(part: u32, text: &str, snapshot: bool) -> v2::Draft {
    v2::Draft {
        chat_id: "c".into(),
        run_id: "r".into(),
        part,
        text: text.into(),
        snapshot,
    }
}

fn agent_text(update: &SessionUpdate) -> Option<&str> {
    match update {
        SessionUpdate::AgentMessageChunk(Content::Text(text)) => Some(&text.text),
        _ => None,
    }
}

fn chunks(outputs: &[Output]) -> Vec<String> {
    outputs
        .iter()
        .filter_map(|output| match output {
            Output::Notice(update) => agent_text(update).map(str::to_owned),
            _ => None,
        })
        .collect()
}

#[test]
fn a_prompt_ends_with_the_run_that_started_after_it() {
    let mut chat = ChatState::default();
    chat.item(&Pictures::default(), text(1, "r0", "earlier run"));
    let (done, mut answer) = oneshot::channel();
    chat.expect("m1".into(), done);
    chat.item(&Pictures::default(), user(2, "m1", "hello"));
    let outputs = chat.item(
        &Pictures::default(),
        ended(3, "r0", v2::RunStatus::Completed),
    );
    assert!(matches!(
        outputs.last(),
        Some(Output::Notice(update)) if matches!(**update, SessionUpdate::Turn(TurnActivity::Ended))
    ));
    assert!(answer.try_recv().unwrap().is_none());
    chat.item(&Pictures::default(), text(4, "r1", "hi"));
    let outputs = chat.item(&Pictures::default(), ended(5, "r1", v2::RunStatus::Stopped));
    let Some(Output::Resolve(sender, result)) = outputs.into_iter().last() else {
        panic!("the prompt resolves");
    };
    let _ = sender.send(result);
    let outcome = answer.try_recv().unwrap().unwrap().unwrap();
    assert_eq!(outcome.stop_reason, StopReason::Cancelled);
}

#[test]
fn a_message_from_another_device_starts_and_ends_a_turn() {
    let mut chat = ChatState::default();
    let outputs = chat.item(&Pictures::default(), user(1, "other-device", "deploy"));
    assert!(matches!(
        outputs.as_slice(),
        [Output::Notice(update)]
            if matches!(&**update, SessionUpdate::Turn(TurnActivity::Started { prompt }) if prompt.len() == 1)
    ));
    chat.item(&Pictures::default(), text(2, "r1", "done"));
    assert!(chat.running());
    let outputs = chat.item(
        &Pictures::default(),
        ended(3, "r1", v2::RunStatus::Completed),
    );
    assert!(matches!(
        outputs.as_slice(),
        [Output::Notice(update)] if matches!(**update, SessionUpdate::Turn(TurnActivity::Ended))
    ));
    assert!(!chat.running());
}

#[test]
fn a_draft_shows_each_new_part_once_and_the_final_text_adds_only_the_rest() {
    let mut chat = ChatState::default();
    assert_eq!(
        chat.draft(draft(1, "Hel", false))
            .as_ref()
            .and_then(agent_text),
        Some("Hel")
    );
    assert!(chat.draft(draft(3, "skipped", false)).is_none());
    assert_eq!(
        chat.draft(draft(2, "lo", false))
            .as_ref()
            .and_then(agent_text),
        Some("lo")
    );
    assert!(chat.draft(draft(2, "Hello", true)).is_none());
    assert_eq!(
        chat.draft(draft(3, " wo", false))
            .as_ref()
            .and_then(agent_text),
        Some(" wo")
    );
    assert_eq!(
        chunks(&chat.item(&Pictures::default(), text(1, "r", "Hello world"))),
        ["rld"]
    );
}

#[test]
fn a_truncated_snapshot_leaves_the_visible_prefix_until_durable_text_arrives() {
    let mut chat = ChatState::default();
    assert_eq!(
        chat.draft(draft(1, "λ", false))
            .as_ref()
            .and_then(agent_text),
        Some("λ")
    );
    assert!(chat.draft(draft(1, "λ", false)).is_none());
    assert!(chat.draft(draft(3, "🐈", false)).is_none());
    assert!(chat.draft(draft(3, "λ🐈", true)).is_none());
    assert!(chat.draft(draft(3, "λ🐈", true)).is_none());
    assert!(chat.draft(draft(4, "another prefix", true)).is_none());
    assert!(chat.draft(draft(5, "!", false)).is_none());
    assert!(chat.draft(draft(6, "", false)).is_none());
    assert!(chat.draft(draft(7, "…", false)).is_none());
    assert_eq!(
        chunks(&chat.item(&Pictures::default(), text(1, "r", "λ中🐈!…."))),
        ["中🐈!…."]
    );
}

#[test]
fn joining_a_draft_mid_run_waits_for_the_complete_text() {
    let mut chat = ChatState::default();
    assert!(chat.draft(draft(2, "λ", true)).is_none());
    assert!(chat.draft(draft(3, "🐈", false)).is_none());
    assert_eq!(
        chunks(&chat.item(&Pictures::default(), text(1, "r", "λ中🐈"))),
        ["λ中🐈"]
    );
}

#[test]
fn restored_agent_text_is_followed_by_only_new_live_text() {
    let mut chat = ChatState::default();
    let restored = chat.replay(&Pictures::default(), text(7, "r", "λ中🐈"));
    assert_eq!(
        restored.iter().filter_map(agent_text).collect::<Vec<_>>(),
        ["λ中🐈"]
    );
    assert!(
        chat.item(&Pictures::default(), text(7, "r", "λ中🐈"))
            .is_empty()
    );
    assert!(chat.item(&Pictures::default(), text(8, "r", "")).is_empty());
    assert_eq!(
        chunks(&chat.item(&Pictures::default(), text(9, "r", "続き"))),
        ["続き"]
    );
}

#[test]
fn durable_text_diverging_from_a_draft_is_delivered_whole() {
    let mut chat = ChatState::default();
    assert!(chat.draft(draft(1, "λ🐈", false)).is_some());
    assert_eq!(
        chunks(&chat.item(&Pictures::default(), text(1, "r", "λ中"))),
        ["λ中"]
    );
}

#[test]
fn a_truncated_durable_item_does_not_repeat_its_already_visible_prefix() {
    let mut chat = ChatState::default();
    assert!(chat.draft(draft(1, "λ中🐈", false)).is_some());
    assert!(chat.draft(draft(4, "λ中", true)).is_none());
    assert!(chunks(&chat.item(&Pictures::default(), text(1, "r", "λ中"))).is_empty());
}

#[test]
#[ignore = "manual Hub streaming adapter CPU and allocation profile"]
fn measure_streamed_draft_projection() {
    use std::io::{Write as _, stdout};
    use std::time::Instant;

    const SAMPLES: usize = 16;
    let fragment = "chunk λ ".repeat(16);
    for parts in [64, 512, 4096] {
        let mut elapsed = Vec::with_capacity(SAMPLES);
        let expected = fragment.repeat(parts as usize);
        let responses: Vec<Vec<_>> = (0..SAMPLES)
            .map(|_| {
                (1..=parts)
                    .map(|part| draft(part, &fragment, false))
                    .collect()
            })
            .collect();
        writeln!(stdout(), "draft profile begin {parts}").unwrap();
        for response in responses {
            let mut chat = ChatState::default();
            let mut bytes = 0;
            let started = Instant::now();
            for draft in response {
                let update = chat.draft(draft).expect("each fragment emits a notice");
                let text = agent_text(&update).expect("each notice contains the fragment");
                bytes += std::hint::black_box(text).len();
            }
            elapsed.push(started.elapsed());
            assert_eq!(bytes, expected.len());
            assert!(
                chat.item(&Pictures::default(), text(1, "r", &expected))
                    .is_empty()
            );
        }
        writeln!(stdout(), "draft profile end {parts}").unwrap();
        elapsed.sort_unstable();
        writeln!(
            stdout(),
            "{} bytes, {parts} parts: {SAMPLES} samples p50={:?} p95={:?}",
            expected.len(),
            elapsed[SAMPLES / 2],
            elapsed[(SAMPLES - 1) * 95 / 100],
        )
        .unwrap();
    }
}

#[test]
fn a_replayed_question_is_not_asked_but_stays_open_until_resolved() {
    let mut chat = ChatState::default();
    let call = item(
        1,
        "r",
        Body::ToolCall(v2::ToolCall {
            call_id: "c1".into(),
            tool: "server.run".into(),
            title: "prod · reboot".into(),
            ..Default::default()
        }),
    );
    let ask = item(
        2,
        "r",
        Body::ApprovalRequest(v2::ApprovalRequest {
            approval_id: "a1".into(),
            call_id: "c1".into(),
        }),
    );
    assert_eq!(chat.replay(&Pictures::default(), call).len(), 1);
    assert!(chat.replay(&Pictures::default(), ask.clone()).is_empty());
    let open = chat.open_approvals();
    assert!(matches!(
        open.as_slice(),
        [Output::Permission { approval, title, .. }] if approval == "a1" && title == "prod · reboot"
    ));
    chat.item(
        &Pictures::default(),
        item(
            3,
            "r",
            Body::ApprovalResolution(v2::ApprovalResolution {
                approval_id: "a1".into(),
                ..Default::default()
            }),
        ),
    );
    assert!(chat.open_approvals().is_empty());
    assert_eq!(chat.last_seq(), 3);
    assert!(
        chat.item(&Pictures::default(), ask).is_empty(),
        "an old item is not applied twice"
    );
}

#[test]
fn live_and_replayed_pictures_keep_their_place_even_when_downloads_fail() {
    fn attachment(name: &str, mime: &str) -> v2::Attachment {
        v2::Attachment {
            name: name.into(),
            mime: mime.into(),
            ..Default::default()
        }
    }
    let incoming = item(
        8,
        "",
        Body::User(v2::UserMessage {
            client_message_id: "another".into(),
            text: "\u{fffc}after 🌕\u{fffc}".into(),
            attachments: vec![
                attachment("one", "image/jpeg"),
                attachment("notes", "text/plain"),
                attachment("two", "image/webp"),
            ],
            ..Default::default()
        }),
    );
    let pictures = Pictures::default();
    let mut chat = ChatState::default();
    assert!(chat.needs_pictures(&incoming));
    let live = chat.item(&pictures, incoming.clone());
    assert!(!chat.needs_pictures(&incoming));
    let Output::Notice(update) = &live[0] else {
        panic!("turn")
    };
    let SessionUpdate::Turn(TurnActivity::Started { prompt }) = &**update else {
        panic!("started")
    };
    let shown = prompt
        .iter()
        .map(|part| match part {
            Content::ResourceReference(link) => link.name.as_str(),
            Content::Text(value) => value.text.as_str(),
            _ => panic!("no bytes were loaded"),
        })
        .collect::<Vec<_>>();
    assert_eq!(shown, ["one", "after 🌕", "two", "notes"]);
    let mut reopened = ChatState::default();
    let restored = reopened
        .replay(&pictures, incoming.clone())
        .into_iter()
        .map(|part| match part {
            SessionUpdate::UserMessageChunk(content) => content,
            _ => panic!("user chunks only"),
        })
        .collect::<Vec<_>>();
    assert_eq!(prompt, &restored);

    let mut sender = ChatState::default();
    let (done, _) = oneshot::channel();
    sender.expect("another".into(), done);
    assert!(!sender.needs_pictures(&incoming));
    assert!(sender.item(&pictures, incoming).is_empty());
}
