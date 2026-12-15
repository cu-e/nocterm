//! Finite thumbnail work retains original list/row generation and installs into MessageList.
use super::{
    AgentPanel,
    image_pipeline::{CompletedPreview, PreviewSource, PreviewTicket},
    message_list::{ActiveListBinding, MessageList},
};
use gpui_kit::{Context, Task};
use nocterm_ai::{images::DecodedPreviewSource, model::content::Content};
pub(super) struct PreviewOperation {
    binding: ActiveListBinding,
    ticket: PreviewTicket,
    work: PreviewWork,
}
enum PreviewWork {
    Source(PreviewSource, crate::ImageDeps),
    Decoded(
        Box<dyn DecodedPreviewSource>,
        crate::image_deps::ImageWorkPermit,
    ),
}
impl PreviewOperation {
    pub(super) fn cached(
        messages: &mut MessageList,
        source: PreviewSource,
        row: Option<usize>,
        cx: &mut Context<AgentPanel>,
    ) -> gpui_kit::AnyElement {
        let key = source.key();
        Self::request(messages, source, row, cx);
        super::entries::EntryRenderer::image(messages.preview_state(&key))
    }
    fn request(
        messages: &mut MessageList,
        source: PreviewSource,
        row: Option<usize>,
        cx: &mut Context<AgentPanel>,
    ) {
        if let Some(binding) = messages.binding()
            && let Some(ticket) = messages.request_preview(&source, row, cx)
        {
            let task = Self {
                binding,
                ticket,
                work: PreviewWork::Source(source, messages.image_deps()),
            }
            .launch(messages, cx);
            messages.install_preview_task(ticket, task);
        }
    }
    pub(super) fn from_decoded(
        messages: &mut MessageList,
        source: &PreviewSource,
        decoded: Box<dyn DecodedPreviewSource>,
        permit: crate::image_deps::ImageWorkPermit,
        cx: &mut Context<AgentPanel>,
    ) {
        let work = PreviewWork::Decoded(decoded, permit);
        if let Some(binding) = messages.binding()
            && let Some(ticket) = messages.request_preview(source, None, cx)
        {
            let task = Self {
                binding,
                ticket,
                work,
            }
            .launch(messages, cx);
            messages.install_preview_task(ticket, task);
        }
    }
    fn launch(self, messages: &MessageList, cx: &mut Context<AgentPanel>) -> Task<()> {
        let Self {
            binding,
            ticket,
            work,
        } = self;
        let reusable = messages.reusable_previews();
        let renderer = cx.svg_renderer();
        let future = cx.background_executor().spawn(async move {
            let bounds = nocterm_ai::images::PreviewBounds::new(640, 640)?;
            let (preview, _permit) = match work {
                PreviewWork::Source(source, images) => {
                    let permit = images.reserve_preview().acquire().await;
                    (
                        images
                            .thumbnailer()
                            .render_preview(source.decode()?, bounds)?,
                        permit,
                    )
                }
                PreviewWork::Decoded(image, permit) => (image.render_preview(bounds)?, permit),
            };
            preview.check_bounds(bounds)?;
            CompletedPreview::from_preview(preview, renderer, &reusable)
        });
        cx.spawn(async move |panel, cx| {
            let result = future.await;
            let _ = panel.update(cx, |panel, cx| {
                panel.on_preview_completed(binding, ticket, result.ok(), cx)
            });
        })
    }
}

impl PreviewOperation {
    pub(super) fn composer_previews(
        messages: &mut MessageList,
        thread: &gpui_kit::Entity<crate::thread::AgentThread>,
        cx: &mut Context<AgentPanel>,
    ) -> Vec<Option<std::sync::Weak<gpui_kit::RenderImage>>> {
        let previews = thread
            .read(cx)
            .composer()
            .images()
            .iter()
            .map(PreviewSource::prompt)
            .collect::<Vec<_>>();
        previews
            .into_iter()
            .map(|source| {
                let key = source.key();
                Self::request(messages, source, None, cx);
                match messages.preview_state(&key) {
                    Some(super::image_pipeline::PreviewState::Ready(image)) => {
                        Some(std::sync::Arc::downgrade(image.rendered()))
                    }
                    _ => None,
                }
            })
            .collect()
    }
}

impl PreviewOperation {
    pub(super) fn queued_previews(
        prompts: &[crate::thread::QueuedPrompt],
        cx: &Context<AgentPanel>,
    ) -> Vec<Vec<gpui_kit::AnyElement>> {
        let panel = cx.weak_entity();
        prompts
            .iter()
            .map(|prompt| {
                prompt
                    .saved()
                    .images
                    .iter()
                    .filter_map(|block| {
                        let Content::Image(image) = block else {
                            return None;
                        };
                        Some(queue_image(
                            PreviewSource::Encoded(image.data.clone()),
                            panel.clone(),
                        ))
                    })
                    .collect()
            })
            .collect()
    }
}

fn queue_image(
    source: PreviewSource,
    panel: gpui_kit::WeakEntity<AgentPanel>,
) -> gpui_kit::AnyElement {
    use gpui_kit::{AvailableSpace, IntoElement as _, Styled as _, canvas, size};
    // The queue measures all rows. Decode only chips that reach its clipped viewport.
    canvas(
        move |bounds, window, cx| {
            if !bounds.intersects(&window.content_mask().bounds) {
                return None;
            }
            let mut element = panel
                .update(cx, |panel, cx| {
                    PreviewOperation::cached(&mut panel.messages, source, None, cx)
                })
                .ok()?;
            element.layout_as_root(
                size(
                    AvailableSpace::Definite(bounds.size.width),
                    AvailableSpace::Definite(bounds.size.height),
                ),
                window,
                cx,
            );
            element.prepaint_at(bounds.origin, window, cx);
            Some(element)
        },
        |_, element, window, cx| {
            if let Some(mut element) = element {
                element.paint(window, cx);
            }
        },
    )
    .size_full()
    .into_any_element()
}
