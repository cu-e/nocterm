//! A searchable dialog that asks the user to pick one value from a short list.
use gpui_kit::{
    App, AppContext as _, SharedString, Window,
    component::{
        WindowExt as _,
        command::{Command, CommandItem, CommandState},
    },
    prelude::*,
    px,
};

/// One row of a choice picker: what it shows, whether it is the current choice, and what it
/// stands for.
#[derive(Clone)]
pub struct PickerOption<T> {
    label: SharedString,
    checked: bool,
    value: T,
}

impl<T> PickerOption<T> {
    pub fn new(label: impl Into<String>, checked: bool, value: T) -> Self {
        Self {
            label: label.into().into(),
            checked,
            value,
        }
    }
}

/// Opens a searchable dialog over `options`. Confirming a row closes the dialog, returns focus
/// to where it was and calls `on_choose` with that row's value; dismissing it calls nothing.
pub fn open_choice_picker<T: Clone + 'static>(
    placeholder: &'static str,
    options: Vec<PickerOption<T>>,
    on_choose: impl Fn(T, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let origin = window.focused(cx);
    let state = cx.new(|cx| CommandState::new_for_plain_choices(window, cx));
    let state = Command::new(&state)
        .items(options.iter().map(|option| {
            CommandItem::new()
                .label(option.label.clone())
                .checked(option.checked)
        }))
        .placeholder(placeholder)
        .bordered(false)
        .max_h(px(420.))
        .on_confirm(move |index, window, cx| {
            let Some(option) = options.get(index.row) else {
                return;
            };
            let value = option.value.clone();
            window.close_dialog(cx);
            if let Some(origin) = &origin {
                window.focus(origin, cx);
            }
            on_choose(value, window, cx);
        })
        .install(cx);
    let field = state.clone();
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .w(px(560.))
            .p_0()
            .close_button(false)
            .child(state.clone())
    });
    field.update(cx, |state, cx| state.focus(window, cx));
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{
        Context, IntoElement, Render, TestAppContext, WindowOptions, div, test::TestWindowExt as _,
    };
    use std::{cell::RefCell, rc::Rc};

    struct Blank;
    impl Render for Blank {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    fn open(
        picked: &Rc<RefCell<Vec<&'static str>>>,
        cx: &mut TestAppContext,
    ) -> gpui_kit::AnyWindowHandle {
        open_options(
            vec![
                PickerOption::new("First", true, "first"),
                PickerOption::new("Second", false, "second"),
            ],
            picked,
            cx,
        )
    }

    fn open_options<T: Clone + 'static>(
        options: Vec<PickerOption<T>>,
        picked: &Rc<RefCell<Vec<T>>>,
        cx: &mut TestAppContext,
    ) -> gpui_kit::AnyWindowHandle {
        let picked = picked.clone();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::init(
                crate::DesignTokens::builtin(),
                nocterm_store::SettingsConfig::in_memory(
                    nocterm_settings::SettingsDocument::default(),
                )
                .install(cx),
                cx,
            );
            let (handle, _) =
                gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Blank))
                    .unwrap();
            handle
                .update(cx, move |_, window, cx| {
                    open_choice_picker(
                        "Pick one",
                        options,
                        move |value, _, _| picked.borrow_mut().push(value),
                        window,
                        cx,
                    );
                })
                .unwrap();
            handle
        })
    }

    #[gpui_kit::test]
    fn query_edits_keep_the_filtered_choices_actionable(cx: &mut TestAppContext) {
        let picked = Rc::new(RefCell::new(Vec::new()));
        let handle = open(&picked, cx);
        cx.update_window(handle, |_, window, cx| window.render_frame(cx))
            .unwrap();
        for segment in ["s", "e", "c"] {
            cx.simulate_input(handle, segment);
            cx.update_window(handle, |_, window, cx| window.render_frame(cx))
                .unwrap();
        }
        cx.update_window(handle, |_, window, cx| window.press("enter", cx))
            .unwrap();
        cx.run_until_parked();
        assert_eq!(*picked.borrow(), ["second"]);
    }

    #[gpui_kit::test]
    fn keyboard_wrap_reveals_the_multiline_last_choice(cx: &mut TestAppContext) {
        let mut options = (0..180)
            .map(|index| PickerOption::new(format!("Choice {index}"), index == 0, index))
            .collect::<Vec<_>>();
        options.push(PickerOption::new(
            "First line\nSecond line\nThird line\nFourth line",
            false,
            180,
        ));
        let picked = Rc::new(RefCell::new(Vec::new()));
        let handle = open_options(options, &picked, cx);
        cx.run_until_parked();

        let first_height = cx
            .update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                assert!(window.try_find("index-path(0,180,0)").is_none());
                let first = window.find("index-path(0,0,0)").bounds();
                window.press("up", cx);
                first.size.height
            })
            .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let viewport = window.find("command-list-container").bounds();
            let last = window.find("index-path(0,180,0)");
            assert_eq!(last.selected(), Some(true));
            let last = last.bounds();
            assert!(last.size.height > first_height);
            assert!(last.top() >= viewport.top() && last.bottom() <= viewport.bottom());
            window.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(*picked.borrow(), [180]);
    }

    #[gpui_kit::test]
    #[ignore = "large choice picker performance fixture; run in isolation"]
    fn measure_choice_picker_filtering(cx: &mut TestAppContext) {
        use std::{io::Write as _, time::Instant};

        for _ in 0..3 {
            let options = (0..1800)
                .map(|index| PickerOption::new(format!("Audit theme {index:04}"), false, index))
                .collect();
            let picked = Rc::new(RefCell::new(Vec::new()));
            let start = Instant::now();
            let handle = open_options(options, &picked, cx);
            cx.update_window(handle, |_, window, cx| window.render_frame(cx))
                .unwrap();
            cx.run_until_parked();
            cx.update_window(handle, |_, window, cx| window.render_frame(cx))
                .unwrap();
            let opened = start.elapsed();

            let start = Instant::now();
            for letter in "audit theme 1732".chars() {
                cx.simulate_input(handle, letter.encode_utf8(&mut [0; 4]));
                cx.update_window(handle, |_, window, cx| window.render_frame(cx))
                    .unwrap();
            }
            let filtered = start.elapsed();
            let start = Instant::now();
            for _ in 0..24 {
                cx.update_window(handle, |_, window, cx| window.render_frame(cx))
                    .unwrap();
            }
            let redrawn = start.elapsed();
            cx.update_window(handle, |_, window, cx| window.press("enter", cx))
                .unwrap();
            cx.run_until_parked();
            assert_eq!(*picked.borrow(), [1732]);
            writeln!(
                std::io::stdout().lock(),
                "1,800 choices: open {:.3} ms, filter {:.3} ms, 24 redraws {:.3} ms",
                opened.as_secs_f64() * 1_000.0,
                filtered.as_secs_f64() * 1_000.0,
                redrawn.as_secs_f64() * 1_000.0,
            )
            .unwrap();
        }
    }

    #[gpui_kit::test]
    fn confirming_a_row_closes_the_dialog_and_reports_its_value(cx: &mut TestAppContext) {
        let picked = Rc::new(RefCell::new(Vec::new()));
        let handle = open(&picked, cx);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.has_active_dialog(cx));
            window.press("down", cx);
            window.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(*picked.borrow(), ["second"]);
        cx.update_window(handle, |_, window, cx| {
            assert!(!window.has_active_dialog(cx));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn dismissing_the_dialog_reports_nothing(cx: &mut TestAppContext) {
        let picked = Rc::new(RefCell::new(Vec::new()));
        let handle = open(&picked, cx);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.press("escape", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert!(picked.borrow().is_empty());
        cx.update_window(handle, |_, window, cx| {
            assert!(!window.has_active_dialog(cx));
        })
        .unwrap();
    }
}
