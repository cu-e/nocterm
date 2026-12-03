// Nocterm modifications, licensed under the upstream Apache-2.0 license.

use gpui::{
    AppContext, Context, Entity, IntoElement, KeyDownEvent, Keystroke, Modifiers, ParentElement,
    Render, Styled, TestAppContext, Window, div, px,
};
use gpui_base::{
    Theme,
    input::{Input, InputEditorStyle, InputState, Textarea, TextareaState},
};
use std::{cell::Cell, rc::Rc};

struct SelectionField {
    state: Entity<InputState>,
}

struct MultilineSelectionField {
    state: Entity<TextareaState>,
}

impl Render for MultilineSelectionField {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Textarea::new(&self.state)
    }
}

#[gpui::test]
fn multiline_selection_refreshes_for_changes_to_alt(cx: &mut TestAppContext) {
    cx.update(gpui_base::init);
    let (view, cx) = cx.add_window_view(|window, cx| MultilineSelectionField {
        state: cx.new(|cx| TextareaState::new(window, cx).default_value("first\nsecond")),
    });
    let state = view.read_with(cx, |view, _| view.state.clone());
    cx.update(|window, cx| {
        window.activate_window();
        state.update(cx, |state, cx| state.focus(window, cx));
        window.draw(cx).clear(cx);
    });
    cx.run_until_parked();
    let notifications = Rc::new(Cell::new(0));
    let _subscription = cx.update(|_, cx| {
        let notifications = notifications.clone();
        cx.observe(&state, move |_, _| {
            notifications.set(notifications.get() + 1)
        })
    });

    let control = Modifiers {
        control: true,
        ..Modifiers::none()
    };
    cx.simulate_modifiers_change(control);
    assert_eq!(notifications.get(), 0, "Ctrl press");
    cx.simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse("ctrl-f13").unwrap(),
        is_held: false,
        prefer_character_input: false,
    });
    let before_release = notifications.get();
    cx.simulate_modifiers_change(Modifiers::none());
    assert_eq!(notifications.get(), before_release, "Ctrl release");

    let alt = Modifiers {
        alt: true,
        ..Modifiers::none()
    };
    cx.simulate_modifiers_change(alt);
    assert_eq!(notifications.get(), before_release + 1);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let while_alt_held = notifications.get();
    cx.simulate_modifiers_change(Modifiers {
        control: true,
        ..alt
    });
    assert_eq!(notifications.get(), while_alt_held);
    cx.simulate_modifiers_change(Modifiers::none());
    assert_eq!(notifications.get(), while_alt_held + 1);
}

impl Render for SelectionField {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(120.))
            .overflow_hidden()
            .child(Input::new(&self.state))
    }
}

#[gpui::test]
fn selected_text_paints_a_clipped_rectangle_and_clears_after_replacement(cx: &mut TestAppContext) {
    cx.update(gpui_base::init);
    for (value, masked, scale) in [
        ("Büro Ως", false, 1.),
        ("שלום مرحبا", false, 1.5),
        ("masked 🔑 password", true, 2.),
        (
            "Long field value crossing the end of a narrow input field",
            false,
            1.5,
        ),
    ] {
        let (view, cx) = cx.add_window_view(move |window, cx| SelectionField {
            state: cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(value)
                    .masked(masked)
            }),
        });
        cx.simulate_scale_factor_change(scale);
        let state = view.read_with(cx, |view, _| view.state.clone());
        cx.update(|window, cx| {
            window.activate_window();
            state.update(cx, |state, cx| {
                state.focus(window, cx);
                state.select_all(window, cx);
            });
            assert_eq!(state.read(cx).selected_range(), 0..value.len());
        });
        cx.run_until_parked();

        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            let color = InputEditorStyle::default()
                .resolved(&Theme::global(cx).tokens)
                .selection;
            let highlights: Vec<_> = window
                .painted_quads()
                .into_iter()
                .filter(|quad| quad.background == color.into())
                .collect();
            assert_eq!(highlights.len(), 1, "{value}");
            let highlight = highlights[0];
            let visible = highlight.bounds.intersect(&highlight.content_mask.bounds);
            assert!(!visible.is_empty(), "{value}");
            assert!(f64::from(visible.right()) <= 120. * f64::from(scale));

            state.update(cx, |state, cx| state.replace_all("replacement", window, cx));
            window.draw(cx).clear(cx);
            assert_eq!(state.read(cx).value().as_str(), "replacement");
            assert!(
                window
                    .painted_quads()
                    .iter()
                    .all(|quad| quad.background != color.into())
            );
        });
    }
}
