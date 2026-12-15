//! Workspace settings use the same section navigation and sizing as connection edits.
use super::ProjectEditor;
use gpui_kit::{
    App, Context, IntoElement, Window,
    base::TestSupportExt as _,
    component::{h_flex, v_flex},
    div,
    prelude::*,
    px, rems,
};
use nocterm_ui::{ActiveDesign as _, IconName, form};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Section {
    #[default]
    General,
    Ai,
    Environment,
}

impl Section {
    fn item(self) -> (&'static str, IconName, &'static str) {
        match self {
            Self::General => ("project-section-general", IconName::Settings, "General"),
            Self::Ai => ("project-section-ai", IconName::Bot, "AI"),
            Self::Environment => (
                "project-section-environment",
                IconName::SquareTerminal,
                "Environment",
            ),
        }
    }

    pub(super) fn width(window: &Window, cx: &App) -> gpui_kit::Pixels {
        rems(cx.design().layout.connection_editor_width).to_pixels(window.rem_size())
    }

    pub(super) fn layout(
        self,
        content: gpui_kit::AnyElement,
        window: &Window,
        cx: &mut Context<ProjectEditor>,
    ) -> impl IntoElement + use<> {
        let rem = window.rem_size();
        let layout = &cx.design().layout;
        let width = rems(layout.connection_nav_width).to_pixels(rem);
        let height = rems(21.)
            .to_pixels(rem)
            .min(window.viewport_size().height - rems(16.).to_pixels(rem))
            .max(px(112.));
        let compact = window.viewport_size().width < rems(33.).to_pixels(rem);
        let buttons = [Self::General, Self::Ai, Self::Environment].map(|section| {
            let (id, icon, title) = section.item();
            form::nav_item(id, icon, title, section == self, cx)
                .test_support()
                .aria_label(title)
                .aria_selected(section == self)
                .on_click(cx.listener(move |editor, _, window, cx| {
                    editor.select_section(section, window, cx);
                }))
        });
        h_flex()
            .items_start()
            .w_full()
            .h(height)
            .min_h_0()
            .gap_4()
            .child(
                v_flex()
                    .flex_shrink_0()
                    .w(if compact { px(116.) } else { width })
                    .gap(px(2.))
                    .children(buttons),
            )
            .child(
                div()
                    .id("project-form-body")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .min_h_0()
                    .px_1()
                    .overflow_y_scroll()
                    .child(content),
            )
    }
}
