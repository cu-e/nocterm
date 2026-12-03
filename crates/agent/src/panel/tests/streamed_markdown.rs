use super::*;
use nocterm_ai::{model::content::Content, thread::Entry};

fn row_height(f: &Fixture, cx: &mut TestAppContext) -> gpui_kit::Pixels {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update_window(f.handle, |_, window, cx| window.render_frame(cx))
            .unwrap();
    }
    cx.update_window(f.handle, |_, window, _| {
        window.find(("agent-entry", 0usize)).bounds().size.height
    })
    .unwrap()
}

#[gpui_kit::test]
fn same_length_history_replacement_updates_the_rendered_message(cx: &mut TestAppContext) {
    let f = fixture(cx);
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    let original = "one two three";
    let replacement = "one\n\ntwo\n\nend";
    assert_eq!(original.len(), replacement.len());
    thread.update(cx, |thread, cx| {
        restore_entries(&f, thread, vec![Entry::Agent(original.into())], cx);
    });
    let before = row_height(&f, cx);
    thread.update(cx, |thread, cx| {
        let mut chat = restored_projection(thread, cx);
        chat.entries = vec![Entry::Agent(replacement.into())];
        chat.times.clear();
        thread.restore_content(chat, cx).unwrap();
        // An authoritative replacement can arrive without any individual row notices.
        cx.notify();
    });
    assert!(row_height(&f, cx) > before + gpui_kit::px(20.));
}

#[gpui_kit::test]
fn an_expanded_thought_renders_appended_paragraphs(cx: &mut TestAppContext) {
    let f = fixture(cx);
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    thread.update(cx, |thread, cx| {
        restore_entries(&f, thread, vec![Entry::Thought("First".into())], cx);
    });
    row_height(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.click(("thought", 0usize), cx);
    })
    .unwrap();
    let before = row_height(&f, cx);
    thread.update(cx, |thread, cx| {
        report_control(
            thread,
            SessionUpdate::AgentThoughtChunk(Content::text("\n\nNext\n\nLast")),
            cx,
        );
    });
    assert!(row_height(&f, cx) > before + gpui_kit::px(20.));
}

#[gpui_kit::test]
#[ignore = "streaming performance fixture; run in isolation"]
fn measure_visible_markdown_stream(cx: &mut TestAppContext) {
    use std::{io::Write as _, time::Instant};

    let f = fixture(cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    let start = "Initial paragraph. ".repeat(768);
    thread.update(cx, |thread, cx| {
        restore_entries(&f, thread, vec![Entry::Agent(start.clone())], cx);
    });
    row_height(&f, cx);
    let fragments: Vec<_> = (0..120)
        .map(|index| format!("\n\n**Paragraph {index:03}** with `code` and *emphasis*."))
        .collect();
    let clock = Instant::now();
    for fragment in &fragments {
        thread.update(cx, |thread, cx| {
            report_control(
                thread,
                SessionUpdate::AgentMessageChunk(Content::text(fragment)),
                cx,
            );
        });
        cx.update_window(f.handle, |_, window, cx| window.render_frame(cx))
            .unwrap();
        cx.run_until_parked();
    }
    let elapsed = clock.elapsed();
    let expected: String = std::iter::once(start.as_str())
        .chain(fragments.iter().map(String::as_str))
        .collect();
    cx.update(|cx| {
        assert!(
            matches!(thread.read(cx).history_entries(), [Entry::Agent(text)] if *text == expected)
        );
    });
    writeln!(
        std::io::stdout().lock(),
        "120 visible Markdown updates: {:.3} ms",
        elapsed.as_secs_f64() * 1_000.0
    )
    .unwrap();
}

#[gpui_kit::test]
#[ignore = "warm transcript row preparation fixture; run in isolation"]
fn measure_completed_message_row_preparation(cx: &mut TestAppContext) {
    use std::{io::Write as _, time::Instant};

    let f = fixture(cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    let text = format!(
        "Completed answer.\n\n<!-- {} -->",
        "Saved source with Unicode 世界. ".repeat(8_192)
    );
    thread.update(cx, |thread, cx| {
        restore_entries(&f, thread, vec![Entry::Agent(text.clone())], cx);
    });
    row_height(&f, cx);

    let mut output = std::io::stdout().lock();
    writeln!(output, "Preparing completed row of {} bytes", text.len()).unwrap();
    for _ in 0..7 {
        let clock = Instant::now();
        for _ in 0..64 {
            thread.update(cx, |thread, cx| {
                thread.mark_dirty(0);
                cx.notify();
            });
            cx.update_window(f.handle, |_, window, cx| window.render_frame(cx))
                .unwrap();
        }
        writeln!(
            output,
            "64 warm transcript frames: {:.3} ms",
            clock.elapsed().as_secs_f64() * 1_000.0
        )
        .unwrap();
    }
    drop(output);
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        window.hover(("agent-entry", 0usize), cx);
        window.click(("copy-message", 0usize), cx);
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some(text.as_str())
        );
    })
    .unwrap();
}

#[gpui_kit::test]
#[ignore = "focus-change performance fixture; run in isolation"]
fn measure_tab_repaint_with_restored_markdown(cx: &mut TestAppContext) {
    use gpui_kit::{InputEvent as _, KeyDownEvent, KeyUpEvent, Keystroke};
    use std::{io::Write as _, time::Instant};

    let f = fixture(cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    for paragraph_count in [8, 4_096] {
        let text = "A completed response with Unicode 世界.\n\n".repeat(paragraph_count);
        thread.update(cx, |thread, cx| {
            restore_entries(&f, thread, vec![Entry::Agent(text)], cx);
        });
        let original_height = row_height(&f, cx);
        let mut output = std::io::stdout().lock();
        for _ in 0..12 {
            let elapsed = cx
                .update_window(f.handle, |_, window, cx| {
                    let composer = f.panel.read(cx).composer_focus(cx);
                    window.focus(&composer, cx);
                    let position = window.find("agent-composer").bounds().center();
                    window.simulate_mouse_move(position, cx);
                    window.draw(cx).clear(cx);
                    assert!(composer.is_focused(window));

                    let start = Instant::now();
                    let tab = Keystroke::parse("tab").unwrap();
                    window.dispatch_event(
                        KeyDownEvent {
                            keystroke: tab.clone(),
                            is_held: false,
                            prefer_character_input: false,
                        }
                        .to_platform_input(),
                        cx,
                    );
                    window.dispatch_event(KeyUpEvent { keystroke: tab }.to_platform_input(), cx);
                    window.draw(cx).clear(cx);
                    let elapsed = start.elapsed();
                    assert!(!composer.is_focused(window));
                    assert_eq!(
                        window.find(("agent-entry", 0usize)).bounds().size.height,
                        original_height
                    );
                    elapsed
                })
                .unwrap();
            writeln!(
                output,
                "{paragraph_count} paragraphs, Tab + draw: {:.3} ms",
                elapsed.as_secs_f64() * 1_000.
            )
            .unwrap();
        }
    }
}
