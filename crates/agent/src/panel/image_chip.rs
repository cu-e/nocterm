//! A fixed-size label shared by editable and sent images. The editor adds its own removal control.
use super::image_pipeline::PreviewState;
use gpui_kit::{
    App, Context, Div, ElementId, ObjectFit, RenderImage, Stateful, TestSupportExt as _, Window,
    component::{ActiveTheme as _, Icon, h_flex, tooltip::Tooltip},
    div, img,
    prelude::*,
    px,
};
use nocterm_ui::IconName;
use std::sync::{Arc, Weak};

#[derive(Clone)]
pub(super) enum ImageChip {
    Loading,
    Ready(Weak<RenderImage>),
    Failed,
}

impl ImageChip {
    pub(super) fn from_preview(state: Option<&PreviewState>) -> Self {
        match state {
            Some(PreviewState::Ready(image)) => Self::Ready(Arc::downgrade(image.rendered())),
            Some(PreviewState::Failed) => Self::Failed,
            _ => Self::Loading,
        }
    }

    pub(super) fn render(
        self,
        id: impl Into<ElementId>,
        selected: bool,
        cx: &App,
    ) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
        let label = h_flex().h_full().gap_1();
        let failed = matches!(self, Self::Failed);
        let label = if let Self::Ready(weak) = self
            && let Some(image) = weak.upgrade()
        {
            // An edit can put a different picture at the same document index.
            label
                .id(("image-tip", image.id.0))
                .child(img(image).size_3().rounded(px(2.)))
                .child("Image")
                .tooltip(move |_, cx| cx.new(|_| ImageTip(weak.clone())).into())
                .into_any_element()
        } else {
            label
                .child(Icon::new(IconName::Image).size_3())
                .child("Image")
                .into_any_element()
        };
        h_flex()
            .id(id)
            .test_support()
            .gap_1()
            .pl_1()
            .rounded(px(4.))
            .bg(if selected {
                cx.theme().accent
            } else {
                cx.theme().background
            })
            .text_xs()
            .whitespace_nowrap()
            .child(label)
            .when(failed, |chip| {
                chip.text_color(cx.theme().danger).tooltip(|_, cx| {
                    cx.new(|_| Tooltip::new("Image could not be loaded."))
                        .into()
                })
            })
    }
}

/// The preview cache remains the sole owner even while the tooltip is open.
struct ImageTip(Weak<RenderImage>);

impl Render for ImageTip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(image) = self.0.upgrade() else {
            return div();
        };
        let natural = image.size(0).map(|side| px(side.0 as f32));
        // GPUI flips tooltips across the pointer near window edges. Leave room
        // for the frame and a transparent pointer gap in either direction.
        let gap = px(8.);
        let frame = px(6.);
        let inset = (gap + frame + px(1.)) * 2. + px(1.);
        let available = window.viewport_size().map(|side| side * 0.5 - inset);
        let scale = (available.width.min(px(320.)) / natural.width)
            .min(available.height.min(px(240.)) / natural.height)
            .min(1.);
        if scale <= 0. {
            return div();
        }
        div().p(gap).child(
            div()
                .id("image-chip-preview")
                .test_support()
                .rounded(px(9.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().muted)
                .shadow_md()
                .p(frame)
                .child(
                    img(image)
                        .w(natural.width * scale)
                        .h(natural.height * scale)
                        .object_fit(ObjectFit::Contain)
                        .rounded(px(4.)),
                ),
        )
    }
}
