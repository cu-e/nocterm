// SPDX-License-Identifier: Apache-2.0

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, Window, div, px,
};

use super::RETAINED_LAYOUTS;
use crate::text::{TextView, TextViewState};

/// The same document shown twice in one window, as a preview beside the
/// text: both `Inline`s share every `InlineState`.
struct Twice {
    state: Entity<TextViewState>,
}

impl Render for Twice {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(300.))
            .child(TextView::new(&self.state))
            .child(TextView::new(&self.state))
    }
}

/// Without the hand-over rule the second copy's prepaint replaced the
/// first copy's entry, and the first copy painted with the second's
/// layout — at the second's bounds.
#[gpui::test]
fn the_same_paragraph_rendered_twice_in_a_frame_keeps_one_layout_and_paints_both(
    cx: &mut TestAppContext,
) {
    cx.update(crate::init);
    let (_, cx) = cx.add_window_view(|_, cx| Twice {
        state: cx
            .new(|cx| TextViewState::markdown("First paragraph.\n\nSecond **paragraph**.", cx)),
    });
    cx.run_until_parked();

    // Frame 1 fills the table, frame 2 reuses it; neither may lose the
    // shaped text of either copy (painting an unmeasured placeholder
    // panics inside GPUI).
    for _ in 0..3 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    let retained = RETAINED_LAYOUTS.with(|layouts| layouts.borrow().entries.len());
    assert_eq!(retained, 2, "one layout per paragraph state");
}

struct Once {
    state: Entity<TextViewState>,
}

impl Render for Once {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(300.)).child(TextView::new(&self.state))
    }
}

/// A paragraph with a code span is laid out by `InlineFlow`, as one
/// `Inline` per wrapped fragment. The fragments' states have to outlive
/// the frame, or every frame shapes the fragments again and leaves the
/// table an entry nobody will take.
#[gpui::test]
fn inline_flow_fragments_keep_their_layouts_across_frames(cx: &mut TestAppContext) {
    cx.update(crate::init);
    let (_, cx) = cx.add_window_view(|_, cx| Once {
        state: cx.new(|cx| TextViewState::markdown("Call `foo` now.", cx)),
    });
    cx.run_until_parked();

    for _ in 0..3 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    // "Call ", "foo" and " now.": three fragments on one line.
    let (retained, alive) = RETAINED_LAYOUTS.with(|layouts| {
        let layouts = layouts.borrow();
        (
            layouts.entries.len(),
            layouts
                .entries
                .values()
                .filter(|retained| retained.state.strong_count() > 0)
                .count(),
        )
    });
    assert_eq!(retained, 3, "one layout per fragment");
    assert_eq!(
        alive, 3,
        "every retained layout belongs to a live fragment state"
    );
}

#[gpui::test]
fn shortening_an_inline_flow_releases_obsolete_fragment_layouts(cx: &mut TestAppContext) {
    cx.update(crate::init);
    let source = "word `code` ".repeat(100);
    let (view, cx) = cx.add_window_view(|_, cx| Once {
        state: cx.new(|cx| TextViewState::markdown(&source, cx)),
    });
    cx.run_until_parked();
    for _ in 0..2 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    view.update(cx, |view, cx| {
        view.state.update(cx, |state, cx| {
            state.set_text("word `code` now", cx);
        });
    });
    cx.run_until_parked();
    for _ in 0..2 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    let alive = RETAINED_LAYOUTS.with(|layouts| {
        layouts
            .borrow()
            .entries
            .values()
            .filter(|retained| retained.state.strong_count() > 0)
            .count()
    });
    assert_eq!(alive, 3, "one live layout per remaining fragment");
}
