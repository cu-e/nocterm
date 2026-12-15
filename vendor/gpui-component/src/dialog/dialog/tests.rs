// Modified by Nocterm contributors; see NOCTERM.md. Licensed under Apache-2.0.
use super::*;
use gpui::{AppContext as _, Bounds, Context, Render, TestAppContext, VisualTestContext, size};

struct DialogHost;

impl Render for DialogHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}

/// A window of `window_size` whose root renders the dialog layer, with
/// motion reduced so the entrance animation settles on its first frame.
pub(crate) fn window(
    cx: &mut TestAppContext,
    window_size: gpui::Size<Pixels>,
) -> &mut VisualTestContext {
    cx.update(|cx| {
        crate::init(cx);
        cx.set_reduce_motion(true);
    });
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|_| DialogHost);
        crate::Root::new(view, window, cx)
    });
    cx.simulate_resize(window_size);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx
}

fn open(
    cx: &mut VisualTestContext,
    build: impl Fn(Dialog, &mut Window, &mut App) -> Dialog + 'static,
) {
    cx.update(|window, cx| window.open_dialog(cx, build));
    cx.run_until_parked();
    // One frame mounts the layer, the next paints it at rest.
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn surface(cx: &mut VisualTestContext, layer_ix: usize) -> Bounds<Pixels> {
    let selector = ["dialog-0", "dialog-1"][layer_ix];
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("dialog layer {layer_ix} was not painted"))
}

/// The clamp must not touch a dialog that already fits: the default width
/// and the tenth-of-the-viewport top offset are the documented contract.
#[gpui::test]
fn a_dialog_that_fits_keeps_its_default_width_and_top_offset(cx: &mut TestAppContext) {
    let cx = window(cx, size(px(1000.), px(800.)));
    open(cx, |dialog, _, _| dialog.title("Fits").child("body"));

    let bounds = surface(cx, 0);
    assert_eq!(bounds.size.width, px(448.));
    assert_eq!(bounds.origin.x, px(276.));
    assert_eq!(bounds.origin.y, px(80.));
}

/// A dialog wider and taller than the window must shrink to the viewport
/// instead of running off both edges. It also gives up the usual top
/// offset so that space is available to its content, while its footer
/// remains inside the surface rather than clipped below it.
#[gpui::test]
fn a_dialog_larger_than_the_window_stays_inside_it(cx: &mut TestAppContext) {
    let viewport = size(px(400.), px(300.));
    let cx = window(cx, viewport);
    open(cx, |dialog, _, _| {
        dialog
            .w(px(800.))
            .title("Too big")
            .child(div().h(px(1000.)).child("tall body"))
            .footer(div().h(px(32.)).debug_selector(|| "footer-probe".into()))
    });

    let bounds = surface(cx, 0);
    let footer = cx.debug_bounds("footer-probe").unwrap();
    let margin = px(16.);
    assert!(
        bounds.origin.x >= margin && bounds.right() <= viewport.width - margin,
        "the dialog ran off the sides: {bounds:?}"
    );
    assert!(
        bounds.bottom() <= viewport.height - margin,
        "the dialog ran off the bottom: {bounds:?}"
    );
    assert_eq!(bounds.origin.y, margin);
    assert!(
        footer.bottom() <= bounds.bottom(),
        "the footer was clipped below the dialog: footer {footer:?}, dialog {bounds:?}"
    );
}

/// `Dialog::button_props` overrides only the fields it sets.
#[gpui::test]
fn dialog_button_props_merge_with_what_the_dialog_already_carries(cx: &mut TestAppContext) {
    let cx = window(cx, size(px(400.), px(300.)));
    cx.update(|_, cx| {
        let dialog = Dialog::new(cx)
            .button_props(DialogButtonProps::default().cancel_text("Keep"))
            .button_props(DialogButtonProps::default().ok_text("Delete"))
            .button_props(DialogButtonProps::default().ok_variant(ButtonVariant::Danger));

        assert_eq!(dialog.button_props.ok_text.as_deref(), Some("Delete"));
        assert_eq!(dialog.button_props.cancel_text.as_deref(), Some("Keep"));
        assert_eq!(dialog.button_props.ok_variant, Some(ButtonVariant::Danger));
    });
}

/// Each stacked dialog steps down 16px; the deepest one must still end
/// above the bottom margin.
#[gpui::test]
fn stacked_dialogs_each_fit_the_window(cx: &mut TestAppContext) {
    let viewport = size(px(400.), px(300.));
    let cx = window(cx, viewport);
    open(cx, |dialog, _, _| {
        dialog.title("First").child(div().h(px(1000.)))
    });
    open(cx, |dialog, _, _| {
        dialog.title("Second").child(div().h(px(1000.)))
    });

    let first = surface(cx, 0);
    let second = surface(cx, 1);
    assert_eq!(second.origin.y, first.origin.y + px(16.));
    assert!(first.bottom() <= viewport.height - px(16.), "{first:?}");
    assert!(second.bottom() <= viewport.height - px(16.), "{second:?}");
    assert!(second.size.height < first.size.height);
}

#[gpui::test]
fn stationary_dialog_opens_at_its_final_bounds_with_motion_enabled(cx: &mut TestAppContext) {
    let cx = window(cx, size(px(1000.), px(800.)));
    cx.update(|_, cx| cx.set_reduce_motion(false));
    open(cx, |dialog, _, _| {
        dialog.stationary().title("Settings").child("body")
    });
    let first = surface(cx, 0);
    assert_eq!(first.origin.y, px(80.));
    cx.update(|window, cx| {
        window.simulate_next_frame(cx);
        window.draw(cx).clear(cx);
    });
    assert_eq!(first, surface(cx, 0));
}
