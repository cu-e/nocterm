//! Sent pictures are atomic objects in the selectable text flow.
use super::{EntryRenderer, ImageChip};
use gpui_kit::{
    App, Window,
    component::text::{
        InlineElement, InlineRenderContext, MarkdownNode, MarkdownParseContext, MarkdownPlugin,
        TextView, markdown_ast,
    },
    div,
    prelude::*,
    rems,
};
use nocterm_ui::IconName;
use std::fmt::Write as _;

const NAME: &str = "prompt-image";
const PREFIX: &str = "#prompt-image-";

pub(super) enum Picture {
    Chip(ImageChip),
    Reference(String),
}

/// Only the slot number enters the parsed document. Each render supplies
/// current weak previews without tying image ownership to the Markdown cache.
#[derive(Default)]
pub(super) struct Pictures(Vec<(usize, Picture)>);

impl Pictures {
    pub(super) fn push(&mut self, source: &mut String, part: usize, picture: Picture) {
        // User punctuation is escaped first. Only these local fragments can
        // produce chips, and they contain neither file paths nor image data.
        let _ = write!(source, "[Image]({PREFIX}{})", self.0.len());
        self.0.push((part, picture));
    }

    pub(super) fn embed(self, view: TextView) -> TextView {
        if self.0.is_empty() {
            view
        } else {
            view.plugin(self)
        }
    }
}

impl MarkdownPlugin for Pictures {
    fn name(&self) -> &str {
        NAME
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        _: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let markdown_ast::Node::Link(link) = node else {
            return None;
        };
        let slot: usize = link.url.strip_prefix(PREFIX)?.parse().ok()?;
        Some(
            MarkdownNode::new(NAME, slot)
                .text("Image")
                .markdown("Image"),
        )
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        _: &InlineRenderContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<InlineElement> {
        let (part, picture) = self.0.get(*node.data::<usize>()?)?;
        let label = match picture {
            Picture::Chip(image) => image
                .clone()
                .render(("user-image", *part), false, cx)
                .h_5()
                .pr_1()
                .into_any_element(),
            Picture::Reference(name) => EntryRenderer::file(name, IconName::Image, cx)
                .max_w(rems(8.))
                .into_any_element(),
        };
        Some(InlineElement::new(div().px_0p5().child(label)))
    }
}
