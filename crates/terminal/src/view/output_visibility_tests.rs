use super::*;

struct SplitTabs {
    first: Entity<TerminalView>,
    second: Entity<TerminalView>,
    show_second: bool,
}

impl Render for SplitTabs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The tab strip reads both views, even when the second grid is absent.
        let first = self.first.read(cx).tab_title(cx);
        let second = self.second.read(cx).tab_title(cx);
        v_flex().child(h_flex().child(first).child(second)).child(
            h_flex()
                .flex_1()
                .child(self.first.clone())
                .when(self.show_second, |row| row.child(self.second.clone())),
        )
    }
}

fn shows(terminal: &TerminalView, character: char) -> bool {
    terminal
        .painted_frame()
        .cells
        .iter()
        .any(|cell| cell.ch == character)
}

#[gpui_kit::test]
fn background_output_skips_redraw_until_the_terminal_is_shown(cx: &mut TestAppContext) {
    let (handle, first, transport) = fixture(cx);
    let (root, second) = cx
        .update_window(handle, |_, window, cx| {
            let terminal = first.read(cx).terminal().read(cx);
            let installed = terminal.installed().clone();
            let spec = terminal.spec().clone();
            let second = cx.new(|cx| TerminalView::new(installed, spec, window, cx));
            let root = window.replace_root(cx, |_, _| SplitTabs {
                first: first.clone(),
                second: second.clone(),
                show_second: false,
            });
            window.render_frame(cx);
            (root, second)
        })
        .unwrap();
    cx.run_until_parked();
    emit(cx, &transport, 1, Event::Connected);
    let invalidations = Rc::new(Cell::new(0));
    let _subscription = cx.update(|cx| {
        let invalidations = invalidations.clone();
        cx.observe(&second, move |_, _| {
            invalidations.set(invalidations.get() + 1)
        })
    });

    for _ in 0..32 {
        emit(cx, &transport, 1, Event::Output(b"\r\nZ".to_vec()));
    }
    assert_eq!(invalidations.get(), 0);

    cx.update_window(handle, |_, window, cx| {
        root.update(cx, |root, cx| {
            root.show_second = true;
            cx.notify();
        });
        window.focus(&first.read(cx).focus_handle(cx), cx);
        window.render_frame(cx);
        let second = second.read(cx);
        assert!(!second.focus_handle(cx).is_focused(window));
        assert!(shows(second, 'Z'));
    })
    .unwrap();

    let before = invalidations.get();
    emit(cx, &transport, 1, Event::Output(b"Y".to_vec()));
    assert!(
        invalidations.get() > before,
        "an unfocused split still updates"
    );

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(shows(second.read(cx), 'Y'));
        root.update(cx, |root, cx| {
            root.show_second = false;
            cx.notify();
        });
        window.render_frame(cx);
    })
    .unwrap();
    let before = invalidations.get();
    emit(cx, &transport, 1, Event::Output(b"X".to_vec()));
    assert_eq!(invalidations.get(), before);

    emit(
        cx,
        &transport,
        1,
        Event::Output(b"\x1b]2;background title\x07".to_vec()),
    );
    cx.update(|cx| {
        assert_eq!(
            second.read(cx).terminal().read(cx).program_title(),
            Some("background title")
        );
    });
    assert!(
        invalidations.get() > before,
        "the hidden tab still publishes its title"
    );
}
