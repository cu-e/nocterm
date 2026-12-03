// Moved by Nocterm contributors; see NOCTERM.md. Licensed under Apache-2.0.
use super::*;
use crate::IconName;
use gpui::{linear_color_stop, linear_gradient, px};

/// A button's announced name is its label, unless it was given one — which
/// is the case an icon-only button and a row-shaped button both need.
#[test]
fn an_explicit_accessibility_label_replaces_the_visible_one() {
    let plain = Button::new("save").label("Save");
    assert_eq!(plain.accessibility_label, None);
    assert_eq!(plain.label.as_deref(), Some("Save"));

    let named = Button::new("row")
        .label("Save")
        .accessibility_label("Save the current document");
    assert_eq!(
        named.accessibility_label.as_deref(),
        Some("Save the current document"),
        "an explicit name must win over the visible label"
    );
    assert_eq!(
        named.label.as_deref(),
        Some("Save"),
        "and must not change what is drawn"
    );
}

#[gpui::test]
fn disabled_legacy_button_keeps_existing_pointer_blocking(cx: &mut gpui::TestAppContext) {
    use std::{cell::Cell, rc::Rc};

    use gpui::{Context, Modifiers, Render, point};

    struct Harness(Rc<Cell<usize>>, Rc<Cell<usize>>);

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let button_clicks = self.0.clone();
            let parent_clicks = self.1.clone();
            div()
                .id("disabled-button-parent")
                .tab_group()
                .size(px(100.))
                .on_click(move |_, _, _| parent_clicks.set(parent_clicks.get() + 1))
                .child(
                    Button::new("disabled-legacy")
                        .disabled(true)
                        .size_full()
                        .on_click(move |_, _, _| button_clicks.set(button_clicks.get() + 1)),
                )
        }
    }

    cx.update(crate::init);
    let button_clicks = Rc::new(Cell::new(0));
    let parent_clicks = Rc::new(Cell::new(0));
    let (_, cx) = cx.add_window_view({
        let button_clicks = button_clicks.clone();
        let parent_clicks = parent_clicks.clone();
        move |_, _| Harness(button_clicks, parent_clicks)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_click(point(px(10.), px(10.)), Modifiers::default());
    cx.update(|window, cx| window.focus_next(cx));
    cx.simulate_keystrokes("enter space");

    assert_eq!(button_clicks.get(), 0);
    assert_eq!(parent_clicks.get(), 0);
    cx.update(|window, cx| assert!(window.focused(cx).is_none()));
}

#[gpui::test]
fn enabled_button_delegates_pointer_enter_and_space_once(cx: &mut gpui::TestAppContext) {
    use std::{cell::Cell, rc::Rc};

    use gpui::{
        ClickEvent, Context, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, Render, point,
    };

    struct Harness(Rc<Cell<usize>>, Rc<Cell<usize>>);

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.0.clone();
            let keyboard_clicks = self.1.clone();
            div().tab_group().size(px(100.)).child(
                Button::new("enabled-legacy")
                    .size_full()
                    .on_click(move |event, _, _| {
                        clicks.set(clicks.get() + 1);
                        if matches!(event, ClickEvent::Keyboard(_)) {
                            keyboard_clicks.set(keyboard_clicks.get() + 1);
                        }
                    }),
            )
        }
    }

    cx.update(crate::init);
    let clicks = Rc::new(Cell::new(0));
    let keyboard_clicks = Rc::new(Cell::new(0));
    let (_, cx) = cx.add_window_view({
        let clicks = clicks.clone();
        let keyboard_clicks = keyboard_clicks.clone();
        move |_, _| Harness(clicks, keyboard_clicks)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_click(point(px(10.), px(10.)), Modifiers::default());
    cx.update(|window, cx| window.focus_next(cx));
    cx.update(|window, cx| {
        assert!(window.focused(cx).is_some());
        window.draw(cx).clear(cx);
    });
    for key in ["enter", "space"] {
        let keystroke = Keystroke::parse(key).unwrap();
        cx.simulate_event(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.simulate_event(KeyUpEvent { keystroke });
    }

    assert_eq!(clicks.get(), 3);
    assert_eq!(keyboard_clicks.get(), 2);
}

#[gpui::test]
fn loading_button_keeps_existing_pointer_blocking(cx: &mut gpui::TestAppContext) {
    use std::{cell::Cell, rc::Rc};

    use gpui::{Context, Modifiers, Render, point};

    struct Harness(Rc<Cell<usize>>, Rc<Cell<usize>>);

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let button_clicks = self.0.clone();
            let parent_clicks = self.1.clone();
            div()
                .id("loading-button-parent")
                .tab_group()
                .size(px(100.))
                .on_click(move |_, _, _| parent_clicks.set(parent_clicks.get() + 1))
                .child(
                    Button::new("loading-legacy")
                        .loading(true)
                        .size_full()
                        .on_click(move |_, _, _| button_clicks.set(button_clicks.get() + 1)),
                )
        }
    }

    cx.update(crate::init);
    let button_clicks = Rc::new(Cell::new(0));
    let parent_clicks = Rc::new(Cell::new(0));
    let (_, cx) = cx.add_window_view({
        let button_clicks = button_clicks.clone();
        let parent_clicks = parent_clicks.clone();
        move |_, _| Harness(button_clicks, parent_clicks)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_click(point(px(10.), px(10.)), Modifiers::default());
    cx.update(|window, cx| window.focus_next(cx));
    cx.simulate_keystrokes("enter space");

    assert_eq!(button_clicks.get(), 0);
    assert_eq!(parent_clicks.get(), 0);
    cx.update(|window, cx| assert!(window.focused(cx).is_some()));
}

#[gpui::test]
fn loading_button_without_callback_still_blocks_parent_activation(cx: &mut gpui::TestAppContext) {
    use std::{cell::Cell, rc::Rc};

    use gpui::{Context, Modifiers, Render, point};

    struct Harness(Rc<Cell<usize>>);

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let parent_clicks = self.0.clone();
            div()
                .id("loading-without-callback-parent")
                .tab_group()
                .size(px(100.))
                .on_click(move |_, _, _| parent_clicks.set(parent_clicks.get() + 1))
                .child(
                    Button::new("loading-without-callback")
                        .loading(true)
                        .size_full(),
                )
        }
    }

    cx.update(crate::init);
    let parent_clicks = Rc::new(Cell::new(0));
    let (_, cx) = cx.add_window_view({
        let parent_clicks = parent_clicks.clone();
        move |_, _| Harness(parent_clicks)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_click(point(px(10.), px(10.)), Modifiers::default());
    cx.update(|window, cx| window.focus_next(cx));
    cx.simulate_keystrokes("enter space");

    assert_eq!(parent_clicks.get(), 0);
    cx.update(|window, cx| assert!(window.focused(cx).is_some()));
}

#[gpui::test]
fn base_activation_is_preserved_and_blocked_while_loading(cx: &mut gpui::TestAppContext) {
    use gpui::{Context, Render, point};
    use std::{cell::Cell, rc::Rc};

    struct Harness {
        clicks: Rc<Cell<usize>>,
        loading: bool,
    }
    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.clicks.clone();
            div().tab_group().child(
                Button::new("close")
                    .with_base(
                        gpui_base::Button::new("close")
                            .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
                    )
                    .loading(self.loading)
                    .size(px(100.)),
            )
        }
    }

    cx.update(crate::init);
    let clicks = Rc::new(Cell::new(0));
    let (view, cx) = cx.add_window_view({
        let clicks = clicks.clone();
        move |_, _| Harness {
            clicks,
            loading: false,
        }
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_click(point(px(10.), px(10.)), Default::default());
    assert_eq!(clicks.get(), 1);

    view.update(cx, |view, cx| {
        view.loading = true;
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_click(point(px(10.), px(10.)), Default::default());
    cx.update(|window, cx| window.focus_next(cx));
    cx.simulate_keystrokes("enter space");
    assert_eq!(clicks.get(), 1);
}

#[gpui::test]
fn test_button_builder(_cx: &mut gpui::TestAppContext) {
    let button = Button::new("complex-button")
        .label("Save Changes")
        .primary()
        .outline()
        .large()
        .tooltip("Click to save")
        .compact()
        .loading(false)
        .disabled(false)
        .selected(false)
        .tab_index(1)
        .tab_stop(true)
        .dropdown_caret(false)
        .rounded(ButtonRounded::Medium)
        .on_click(|_, _, _| {});

    assert_eq!(button.label, Some("Save Changes".into()));
    assert_eq!(button.variant, ButtonVariant::Primary);
    assert!(button.outline);
    assert_eq!(button.size, Size::Large);
    assert!(button.tooltip.is_some());
    assert!(button.compact);
    assert!(!button.loading);
    assert!(!button.disabled);
    assert!(!button.selected);
    assert_eq!(button.toggled, None);
    assert_eq!(button.tab_index, 1);
    assert!(button.tab_stop);
    assert!(!button.dropdown_caret);
    assert!(matches!(button.rounded, ButtonRounded::Medium));
}

/// A button paints an open popup the way it paints a selection, but the
/// two states are stored apart, so a caller can read back which one it set
/// and a later design can tell them apart visually.
#[test]
fn an_open_trigger_is_stored_apart_from_a_selected_one() {
    let open = Button::new("trigger").open(true);
    assert!(open.is_open());
    assert!(!open.is_selected());
    assert!(open.shows_selected_style());

    let selected = Button::new("trigger").selected(true);
    assert!(selected.is_selected());
    assert!(!selected.is_open());
    assert!(selected.shows_selected_style());

    assert!(!Button::new("trigger").shows_selected_style());
}

#[test]
fn selected_trigger_presentation_does_not_imply_toggled_accessibility() {
    let selected = Button::new("menu-trigger").selected(true);
    assert!(selected.selected);
    assert_eq!(selected.toggled, None);

    let selected_toggle = Button::new("explicit-toggle").selected(true).toggled(true);
    assert!(selected_toggle.selected);
    assert_eq!(selected_toggle.toggled, Some(true));
}

/// A loading button must be as inert as a disabled one. `interactive` is what
/// gates the hover and active styling, the `cursor_pointer` of link buttons and
/// the `mouse_down` handler, none of which depend on a listener being set.
#[gpui::test]
fn test_button_loading_is_not_interactive(_cx: &mut gpui::TestAppContext) {
    assert!(Button::new("test").interactive());
    assert!(!Button::new("test").loading(true).interactive());
    assert!(!Button::new("test").disabled(true).interactive());
    assert!(
        !Button::new("test")
            .loading(true)
            .disabled(true)
            .interactive()
    );

    // Loading gates hovering even when an `on_hover` listener is set.
    let loading = Button::new("test").loading(true).on_hover(|_, _, _| {});
    assert!(!loading.hoverable());
}

/// `selected` is styling only; the toggle state must be opted into, so that
/// ordinary buttons are not announced as toggle buttons.
#[gpui::test]
fn test_button_variant_methods(_cx: &mut gpui::TestAppContext) {
    // Test variant check methods
    assert!(ButtonVariant::Link.is_link());
    assert!(ButtonVariant::Text.is_text());
    assert!(ButtonVariant::Ghost.is_ghost());

    // Test no_padding logic
    assert!(ButtonVariant::Link.no_padding());
    assert!(ButtonVariant::Text.no_padding());
    assert!(!ButtonVariant::Ghost.no_padding());
}

#[gpui::test]
fn link_button_prepaints_its_child(cx: &mut gpui::TestAppContext) {
    use gpui::{Context, Render};

    struct LinkButtonHarness;

    impl Render for LinkButtonHarness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Button::new("link-button").link().child(
                div()
                    .debug_selector(|| "link-button-child".into())
                    .child("Visible link button"),
            )
        }
    }

    cx.update(crate::init);
    let (_, cx) = cx.add_window_view(|_, _| LinkButtonHarness);
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let bounds = cx
        .debug_bounds("link-button-child")
        .expect("link button child must participate in layout and prepaint");
    assert!(bounds.size.width > px(0.));
    assert!(bounds.size.height > px(0.));
}

#[gpui::test]
fn base_slot_prepaints_complete_button_content(cx: &mut gpui::TestAppContext) {
    use gpui::{Context, Render};

    struct CompleteButtonHarness;

    impl Render for CompleteButtonHarness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .child(
                    Button::new("complete-button")
                        .icon(IconName::Plus)
                        .label("Create")
                        .child(
                            div()
                                .debug_selector(|| "button-custom-content".into())
                                .child("Details"),
                        )
                        .dropdown_caret(true),
                )
                .child(
                    Button::new("loading-button")
                        .icon(IconName::Plus)
                        .loading_icon(IconName::Loader)
                        .loading(true)
                        .label("Creating")
                        .dropdown_caret(true),
                )
        }
    }

    cx.update(crate::init);
    let (_, cx) = cx.add_window_view(|_, _| CompleteButtonHarness);
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let bounds = cx
        .debug_bounds("button-custom-content")
        .expect("application content must prepaint through the Base child seam");
    assert!(bounds.size.width > px(0.));
    assert!(bounds.size.height > px(0.));
}

#[gpui::test]
fn test_outline_selected_uses_outline_active_style(cx: &mut gpui::TestAppContext) {
    cx.update(crate::init);
    let window = cx.add_empty_window();
    window.update(|_, cx| {
        let variant = ButtonVariant::Danger;
        let active_style = variant.active(true, cx.theme());
        let selected_style = variant.selected(true, cx.theme());

        assert_eq!(selected_style.bg, active_style.bg);
        assert_eq!(selected_style.border, active_style.border);
        assert_eq!(selected_style.fg, cx.theme().danger);
        assert_ne!(selected_style.bg, cx.theme().tokens.danger_active.into());
    });
}

#[gpui::test]
fn test_primary_button_uses_gradient_background_tokens(cx: &mut gpui::TestAppContext) {
    cx.update(crate::init);
    let window = cx.add_empty_window();
    window.update(|_, cx| {
        let config = serde_json::from_value::<crate::ThemeConfig>(serde_json::json!({
            "name": "Gradient",
            "mode": "light",
            "colors": {
                "button.primary.background": "linear-gradient(135deg, #4F46E5, #06B6D4)",
                "button.primary.hover.background": "linear-gradient(145deg, #4338CA, #0891B2)",
                "button.primary.active.background": "linear-gradient(155deg, #3730A3, #0E7490)"
            }
        }))
        .unwrap();
        crate::Theme::global_mut(cx).apply_config(&std::rc::Rc::new(config));

        assert_eq!(
            ButtonVariant::Primary.normal(false, cx.theme()).bg,
            cx.theme().tokens.button_primary.into()
        );
        assert_eq!(
            ButtonVariant::Primary.hovered(false, cx.theme()).bg,
            cx.theme().tokens.button_primary_hover.into()
        );
        assert_eq!(
            ButtonVariant::Primary.active(false, cx.theme()).bg,
            cx.theme().tokens.button_primary_active.into()
        );
    });
}

#[gpui::test]
fn test_outline_primary_keeps_original_depth(cx: &mut gpui::TestAppContext) {
    cx.update(crate::init);
    let window = cx.add_empty_window();
    window.update(|_, cx| {
        let config = serde_json::from_value::<crate::ThemeConfig>(serde_json::json!({
            "name": "Outline Depth",
            "mode": "light",
            "colors": {
                "primary.background": "linear-gradient(180deg, #111827, #020617)",
                "primary.hover.background": "linear-gradient(180deg, #1F2937, #111827)",
                "primary.active.background": "linear-gradient(180deg, #020617, #000000)"
            }
        }))
        .unwrap();
        crate::Theme::global_mut(cx).apply_config(&std::rc::Rc::new(config));

        assert_eq!(
            ButtonVariant::Primary.normal(true, cx.theme()).bg,
            cx.theme().tokens.primary.background.opacity(0.1)
        );
        assert_eq!(
            ButtonVariant::Primary.hovered(true, cx.theme()).bg,
            cx.theme().tokens.primary_hover.background.opacity(0.2)
        );
        assert_eq!(
            ButtonVariant::Primary.active(true, cx.theme()).bg,
            cx.theme().tokens.primary_active.background.opacity(0.4)
        );
    });
}

#[gpui::test]
fn test_outline_buttons_use_semantic_gradient_tokens(cx: &mut gpui::TestAppContext) {
    cx.update(crate::init);
    let window = cx.add_empty_window();
    window.update(|_, cx| {
        let config = serde_json::from_value::<crate::ThemeConfig>(serde_json::json!({
            "name": "Outline Gradient",
            "mode": "light",
            "colors": {
                "primary.background": "linear-gradient(180deg, #111827, #020617)",
                "primary.hover.background": "linear-gradient(180deg, #1F2937, #111827)",
                "primary.active.background": "linear-gradient(180deg, #020617, #000000)",
                "button.primary.background": "linear-gradient(180deg, #FFFFFF, #E5E7EB)",
                "button.primary.hover.background": "linear-gradient(180deg, #F9FAFB, #E5E7EB)",
                "button.primary.active.background": "linear-gradient(180deg, #E5E7EB, #D1D5DB)",
                "danger.background": "linear-gradient(180deg, #EF4444, #DC2626)",
                "danger.hover.background": "linear-gradient(180deg, #F87171, #EF4444)",
                "danger.active.background": "linear-gradient(180deg, #DC2626, #B91C1C)",
                "button.danger.background": "linear-gradient(180deg, #FEF2F2, #FEE2E2)",
                "button.danger.hover.background": "linear-gradient(180deg, #FEE2E2, #FECACA)",
                "button.danger.active.background": "linear-gradient(180deg, #FECACA, #FCA5A5)"
            }
        }))
        .unwrap();
        crate::Theme::global_mut(cx).apply_config(&std::rc::Rc::new(config));

        assert_eq!(
            ButtonVariant::Primary.normal(true, cx.theme()).bg,
            cx.theme().tokens.primary.background.opacity(0.1)
        );
        assert_eq!(
            ButtonVariant::Danger.normal(true, cx.theme()).bg,
            cx.theme().tokens.danger.background.opacity(0.1)
        );
        assert_eq!(
            ButtonVariant::Danger.hovered(true, cx.theme()).bg,
            cx.theme().tokens.danger_hover.background.opacity(0.2)
        );
        assert_eq!(
            ButtonVariant::Danger.active(true, cx.theme()).bg,
            cx.theme().tokens.danger_active.background.opacity(0.4)
        );
        assert_eq!(
            ButtonVariant::Primary.normal(false, cx.theme()).bg,
            cx.theme().tokens.button_primary.into()
        );
        assert_eq!(
            ButtonVariant::Danger.normal(false, cx.theme()).bg,
            linear_gradient(
                180.,
                linear_color_stop(crate::try_parse_color("#FEF2F2").unwrap(), 0.),
                linear_color_stop(crate::try_parse_color("#FEE2E2").unwrap(), 1.)
            )
        );
    });
}

#[gpui::test]
fn test_disabled_outline_buttons_keep_semantic_backgrounds(cx: &mut gpui::TestAppContext) {
    cx.update(crate::init);
    let window = cx.add_empty_window();
    window.update(|_, cx| {
        let config = serde_json::from_value::<crate::ThemeConfig>(serde_json::json!({
            "name": "Disabled Outline Gradient",
            "mode": "light",
            "colors": {
                "primary.background": "linear-gradient(180deg, #111827, #020617)",
                "button.primary.background": "linear-gradient(180deg, #FFFFFF, #E5E7EB)",
                "danger.background": "linear-gradient(180deg, #EF4444, #DC2626)",
                "button.danger.background": "linear-gradient(180deg, #E5E7EB, #D1D5DB)"
            }
        }))
        .unwrap();
        crate::Theme::global_mut(cx).apply_config(&std::rc::Rc::new(config));

        assert_eq!(
            ButtonVariant::Primary.disabled(true, cx.theme()).bg,
            cx.theme()
                .tokens
                .primary
                .background
                .opacity(0.1)
                .opacity(0.5)
        );
        assert_eq!(
            ButtonVariant::Danger.disabled(true, cx.theme()).bg,
            cx.theme()
                .tokens
                .danger
                .background
                .opacity(0.1)
                .opacity(0.5)
        );
        assert_ne!(
            ButtonVariant::Danger.disabled(true, cx.theme()).bg,
            cx.theme().input_background().opacity(0.5).into()
        );
        assert_ne!(
            ButtonVariant::Danger.disabled(true, cx.theme()).bg,
            cx.theme().tokens.button_danger.background.opacity(0.15)
        );
    });
}

#[gpui::test]
fn button_paints_controlled_states_and_instance_overrides(cx: &mut gpui::TestAppContext) {
    use gpui::{Background, Context, Render, size};
    use std::{cell::Cell, rc::Rc};

    // Values are set by the owner, not inferred from transient pointer state.
    #[derive(Clone, Copy)]
    struct State {
        selected: bool,
        open: bool,
        disabled: bool,
        override_color: bool,
    }

    struct Host(Rc<Cell<State>>);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let state = self.0.get();
            div().p_10().child(
                Button::new("action")
                    .primary()
                    .outline()
                    .label("Action")
                    .selected(state.selected)
                    .open(state.open)
                    .disabled(state.disabled)
                    .when(state.override_color, |button| {
                        button.bg(gpui::rgb(0x123456))
                    }),
            )
        }
    }

    cx.update(crate::init);
    let state = Rc::new(Cell::new(State {
        selected: false,
        open: false,
        disabled: false,
        override_color: false,
    }));
    let window = cx.open_window(size(px(200.), px(100.)), {
        let state = state.clone();
        move |_, _| Host(state)
    });
    cx.run_until_parked();
    for (selected, open, disabled, override_color) in [
        (false, false, false, false),
        (true, false, false, false),
        (false, true, false, false),
        (false, false, true, false),
        (true, true, true, false),
        (true, false, true, true),
        (false, false, false, true),
        (false, false, false, false),
    ] {
        state.set(State {
            selected,
            open,
            disabled,
            override_color,
        });
        window.update(cx, |_, window, _| window.refresh()).unwrap();
        cx.run_until_parked();
        window.update(cx, |_, window, cx| {
            let theme = cx.theme();
            let expected: Background = if override_color {
                gpui::rgb(0x123456).into()
            } else if disabled {
                theme.tokens.primary.background.opacity(0.1).opacity(0.5)
            } else if selected || open {
                theme.tokens.primary_active.background.opacity(0.4)
            } else {
                theme.tokens.primary.background.opacity(0.1)
            };
            assert!(window.painted_quads().iter().any(|quad| quad.background == expected),
                "missing painted background for selected={selected} open={open} disabled={disabled} override={override_color}");
        }).unwrap();
    }
}
