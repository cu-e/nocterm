//! Restoring a provider-owned transcript through the open-session route.
use super::*;
use nocterm_ai::thread::Entry;

fn reopen_with_chunks(
    parts: usize,
    chunk_bytes: usize,
    cx: &mut TestAppContext,
) -> std::time::Duration {
    let f = fixture(cx);
    f.connector.info.lock().unwrap().capabilities.keeps_history = true;
    let mut saved = restoration::empty_chat(&f);
    saved.header.title = Some("Saved title".into());
    saved.entries = vec![Entry::Agent("Saved placeholder".into())];
    let thread = restoration::restore_released(&f, saved, cx);
    *f.commands.restore_history.lock().unwrap() = Some(
        (0..parts)
            .map(|index| {
                let mut text = "x".repeat(chunk_bytes);
                text.replace_range(..1, if index % 2 == 0 { "a" } else { "b" });
                SessionUpdate::AgentMessageChunk(Content::text(text))
            })
            .collect(),
    );
    let started = std::time::Instant::now();
    cx.update(|cx| activate_thread(&thread, cx));
    cx.run_until_parked();
    let elapsed = started.elapsed();
    assert_eq!(f.commands.restores.lock().unwrap().len(), 1);
    cx.update(|cx| {
        let transcript = thread.read(cx).transcript();
        let [Entry::Agent(text)] = transcript.entries.as_slice() else {
            panic!("provider history replaces the saved contents");
        };
        assert_eq!(transcript.title.as_deref(), Some("Saved title"));
        assert_eq!(text.len(), parts * chunk_bytes);
        for (index, chunk) in text.as_bytes().chunks_exact(chunk_bytes).enumerate() {
            assert_eq!(chunk[0], if index % 2 == 0 { b'a' } else { b'b' });
            assert!(chunk[1..].iter().all(|&byte| byte == b'x'));
        }
    });
    elapsed
}

#[gpui_kit::test]
fn the_provider_history_replaces_saved_rows_and_keeps_the_title(cx: &mut TestAppContext) {
    reopen_with_chunks(3, 12, cx);
}

#[gpui_kit::test]
#[ignore = "manual measurement of the provider history open-session path"]
fn measure_provider_history_restore(cx: &mut TestAppContext) {
    use std::io::Write as _;
    let size = std::env::var("NOCTERM_PROVIDER_HISTORY_PROFILE").unwrap();
    let (parts, chunk_bytes) = match size.as_str() {
        "short" => (24, 1024),
        "wide" => (621, 64_007),
        "large" => (1500, 64_007),
        _ => panic!("choose short, wide or large"),
    };
    let elapsed = reopen_with_chunks(parts, chunk_bytes, cx);
    writeln!(
        std::io::stdout().lock(),
        "provider_restore parts={parts} chunk_bytes={chunk_bytes} wall_ns={}",
        elapsed.as_nanos()
    )
    .unwrap();
}

fn reopen_with_tools(rows: usize, cx: &mut TestAppContext) -> std::time::Duration {
    use nocterm_ai::model::tools::{ToolChanges, ToolPatch, ToolRecord, ToolStatus};
    let f = fixture(cx);
    f.connector.info.lock().unwrap().capabilities.keeps_history = true;
    let mut saved = restoration::empty_chat(&f);
    saved.header.title = Some("Saved title".into());
    saved.entries = vec![Entry::Agent("Saved placeholder".into())];
    let thread = restoration::restore_released(&f, saved, cx);
    let updates = (0..rows)
        .flat_map(|index| {
            let id = format!("tool-{index:05}");
            [
                SessionUpdate::ToolCall(Box::new(ToolRecord::new(id.as_str(), "pending"))),
                SessionUpdate::ToolCallUpdate(Box::new(ToolPatch::new(
                    id,
                    ToolChanges::default()
                        .title("restored result")
                        .status(ToolStatus::Succeeded),
                ))),
            ]
        })
        .collect();
    *f.commands.restore_history.lock().unwrap() = Some(updates);
    let started = std::time::Instant::now();
    cx.update(|cx| activate_thread(&thread, cx));
    cx.run_until_parked();
    let elapsed = started.elapsed();
    assert_eq!(f.commands.restores.lock().unwrap().len(), 1);
    cx.update(|cx| {
        let transcript = thread.read(cx).transcript();
        assert_eq!(transcript.title.as_deref(), Some("Saved title"));
        assert_eq!(transcript.entries.len(), rows);
        for (index, entry) in transcript.entries.iter().enumerate() {
            let Entry::Tool(call) = entry else {
                panic!("expected a restored tool row");
            };
            assert_eq!(call.id.as_str(), format!("tool-{index:05}"));
            assert_eq!(call.title, "restored result");
            assert_eq!(call.status, ToolStatus::Succeeded);
        }
    });
    elapsed
}

#[gpui_kit::test]
fn reopening_a_provider_session_restores_every_tool_patch(cx: &mut TestAppContext) {
    reopen_with_tools(128, cx);
}

#[gpui_kit::test]
#[ignore = "manual measurement of dense tool restoration through the open-session path"]
fn measure_dense_provider_history_restore(cx: &mut TestAppContext) {
    use std::io::Write as _;
    let rows = std::env::var("NOCTERM_PROFILE_REPLAY_ROWS")
        .unwrap_or_else(|_| "16000".into())
        .parse()
        .unwrap();
    let elapsed = reopen_with_tools(rows, cx);
    writeln!(
        std::io::stdout().lock(),
        "tool_restore rows={rows} wall_ns={}",
        elapsed.as_nanos()
    )
    .unwrap();
}
