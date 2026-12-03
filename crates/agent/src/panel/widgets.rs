//! Small pieces of the agent panel's look, shared by its parts.
use nocterm_ai::model::tools::ToolStatus;
use std::time::Duration;

use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::{
    AnyElement, App, DefiniteLength, ImageSource, IntoElement, ObjectFit, SharedString, Size,
    TestSupportExt as _,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonCustomVariant, ButtonVariants as _},
        h_flex,
        shimmer::ShimmerText,
        text::{TextView, TextViewStyle},
        tooltip::Tooltip,
    },
    div,
    prelude::*,
    px, rems, size,
};
use nocterm_ai::thread::Entry;
use nocterm_ui::IconName;

use crate::thread::Attachment;

// Inline Markdown image URLs never trigger a resource request. Images travel
// through explicit ACP image blocks and the same bounded validation as attachments.
const MARKDOWN_IMAGE: &str = "![";
const HTML_IMAGE: &str = "<img";

pub(super) fn safe_markdown(text: &str) -> String {
    match (text.contains(MARKDOWN_IMAGE), text.contains(HTML_IMAGE)) {
        (false, false) => text.to_owned(),
        (true, false) => text.replace(MARKDOWN_IMAGE, "["),
        (false, true) => text.replace(HTML_IMAGE, "&lt;img"),
        (true, true) => text
            .replace(MARKDOWN_IMAGE, "[")
            .replace(HTML_IMAGE, "&lt;img"),
    }
}

/// A marker completed by a new chunk may change the previously sanitized text.
pub(super) fn safe_markdown_extension(text: &str, previous: usize) -> Option<String> {
    let tail = text.get(previous..)?;
    let prefix = &text[..previous];
    for marker in [MARKDOWN_IMAGE, HTML_IMAGE] {
        if (1..marker.len())
            .any(|split| prefix.ends_with(&marker[..split]) && tail.starts_with(&marker[split..]))
        {
            return None;
        }
    }
    Some(safe_markdown(tail))
}

/// A compact visible label; the original text remains available in tooltips and data.
pub(super) fn single_line_label(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn short_hover_label(text: &str) -> String {
    let text = single_line_label(text);
    let mut chars = text.chars();
    let mut label: String = chars.by_ref().take(160).collect();
    if chars.next().is_some() {
        label.push('…');
    }
    label
}

pub(super) fn mode_label(state: &crate::thread::ChatConfig) -> String {
    state
        .modes()
        .and_then(|modes| {
            let selected = state.current_mode().unwrap_or(&modes.current);
            modes
                .choices
                .iter()
                .find(|mode| &mode.id == selected)
                .map(|mode| mode.name.clone())
        })
        .unwrap_or_else(|| "Mode".into())
}
/// The workspace's tab strip height.
pub(super) const HEADER_HEIGHT: f32 = 32.;

pub(super) fn menu_row(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    cx: &App,
) -> Button {
    menu_row_with(id, label, None, cx)
}
/// A menu row with `leading` in place of an icon, before the label.
pub(super) fn menu_row_with(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    leading: Option<gpui_kit::AnyElement>,
    cx: &App,
) -> Button {
    let label = label.into();
    Button::new(id)
        .custom(menu_variant(cx))
        .small()
        .w_full()
        .accessibility_label(label.clone())
        .tooltip(label.clone())
        .children(leading)
        .child(div().w_full().min_w_0().truncate().text_left().child(label))
}
pub(super) fn relative_prompt_time(elapsed: Option<Duration>) -> String {
    let Some(elapsed) = elapsed else {
        return "No requests yet".into();
    };
    let elapsed = elapsed.as_secs();
    match elapsed {
        0..60 => "Just now".into(),
        60..120 => "1 minute ago".into(),
        120..3600 => format!("{} minutes ago", elapsed / 60),
        3600..7200 => "1 hour ago".into(),
        7200..86400 => format!("{} hours ago", elapsed / 3600),
        86400..172800 => "1 day ago".into(),
        _ => format!("{} days ago", elapsed / 86400),
    }
}

pub(super) fn menu_variant(cx: &App) -> ButtonCustomVariant {
    let surface = cx.theme().muted;
    ButtonCustomVariant::new(cx)
        .foreground(cx.theme().foreground)
        .hover(surface.blend(cx.theme().foreground.opacity(0.10)))
        .active(surface.blend(cx.theme().foreground.opacity(0.18)))
}
pub(super) fn attachment_icon(attachment: &Attachment) -> IconName {
    match attachment {
        Attachment::Group(_) => IconName::FolderTree,
        Attachment::Connection(_) => IconName::Server,
        Attachment::Terminal(_) | Attachment::UnavailableLocal(_) => IconName::Terminal,
    }
}
/// A saved server's system icon, the size of a menu icon.
pub(super) fn server_image(icon: ImageSource) -> AnyElement {
    visible_server_raster(
        icon,
        ObjectFit::Contain,
        size(rems(1.).into(), rems(1.).into()),
    )
}

pub(super) fn flag_image(flag: ImageSource) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .rounded_xs()
        .overflow_hidden()
        .child(visible_server_raster(
            flag,
            ObjectFit::Cover,
            size(px(16.).into(), px(11.).into()),
        ))
}

fn visible_server_raster(
    image: ImageSource,
    fit: ObjectFit,
    dimensions: Size<DefiniteLength>,
) -> AnyElement {
    let ImageSource::Custom(load) = image else {
        return gpui_kit::img(image)
            .w(dimensions.width)
            .h(dimensions.height)
            .flex_shrink_0()
            .object_fit(fit)
            .into_any_element();
    };
    // The menu lays out every server. Only visible artwork needs a raster.
    gpui_kit::canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            if bounds.intersects(&window.content_mask().bounds)
                && let Some(Ok(image)) = load(window, cx)
                && image.frame_count() > 0
            {
                let image_bounds = fit.get_bounds(bounds, image.size(0));
                if let Err(error) =
                    window.paint_image(bounds, image_bounds, Default::default(), image, 0, false)
                {
                    tracing::warn!(%error, "could not paint saved server image");
                }
            }
        },
    )
    .w(dimensions.width)
    .h(dimensions.height)
    .flex_shrink_0()
    .into_any_element()
}
pub(super) fn running_dot(cx: &App) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .size(px(5.))
        .rounded_full()
        .bg(cx.theme().success)
}
pub(super) fn entry_is_live(entries: &[Entry], index: usize, generating: bool) -> bool {
    generating
        && match entries.get(index) {
            Some(Entry::Thought(_) | Entry::Agent(_)) => index + 1 == entries.len(),
            Some(Entry::Tool(call)) => {
                matches!(call.status, ToolStatus::Pending | ToolStatus::Running)
            }
            _ => false,
        }
}
pub(super) fn activity_text(
    id: impl Into<gpui_kit::ElementId>,
    text: String,
    live: bool,
    cx: &App,
) -> gpui_kit::AnyElement {
    let text = single_line_label(&text);
    let label = div().flex_1().min_w_0().max_w_full().truncate().text_sm();
    if live {
        label
            .child(
                ShimmerText::new(text)
                    .id(id)
                    .text_color(cx.theme().muted_foreground)
                    .highlight_color(
                        cx.theme()
                            .muted_foreground
                            .blend(cx.theme().foreground.opacity(0.18)),
                    ),
            )
            .into_any_element()
    } else {
        label
            .text_color(cx.theme().muted_foreground)
            .child(text)
            .into_any_element()
    }
}
pub(super) fn chat_markdown(id: impl Into<gpui_kit::ElementId>, text: String) -> TextView {
    chat_text(TextView::markdown(id, text))
}
/// [`chat_markdown`] drawing a row's kept, already parsed state.
pub(super) fn chat_markdown_in(
    state: &gpui_kit::Entity<gpui_kit::component::text::TextViewState>,
) -> TextView {
    chat_text(TextView::new(state))
}
fn chat_text(view: TextView) -> TextView {
    let mut code_block = gpui_kit::StyleRefinement::default().text_sm();
    code_block.overflow.x = Some(gpui_kit::Overflow::Scroll);
    view.selectable(true)
        .text_sm()
        .min_w_0()
        .style(TextViewStyle {
            paragraph_gap: rems(0.5),
            heading_base_font_size: px(14.),
            code_block,
            ..Default::default()
        })
        .code_block_actions(|block, _, _| {
            Clipboard::new("copy")
                .value(block.code())
                .tooltip("Copy code")
        })
        .table_actions(|table, _, _| {
            Clipboard::new("copy")
                .value(table.markdown.clone())
                .tooltip("Copy table")
        })
}

pub(super) fn disclosure_header(
    id: impl Into<gpui_kit::ElementId>,
    activity_id: impl Into<gpui_kit::ElementId>,
    icon: IconName,
    title: String,
    live: bool,
    expanded: bool,
    cx: &App,
) -> Button {
    let hover_label = short_hover_label(&title);
    let mut button = Button::new(id)
        .text()
        .text_color(cx.theme().muted_foreground)
        .small()
        .w_full()
        .min_w_0()
        .max_w_full()
        .px_0()
        .accessibility_label(title.clone())
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .justify_start()
                .gap_2()
                .child(gpui_kit::component::Icon::new(icon).small().flex_shrink_0())
                .child(activity_text(activity_id, title, live, cx))
                .child(
                    gpui_kit::component::Icon::new(if expanded {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .small()
                    .flex_shrink_0(),
                ),
        );
    button.interactivity().tooltip(move |window, cx| {
        let label = hover_label.clone();
        Tooltip::element(move |_, _| {
            div()
                .id("agent-activity-tooltip")
                .test_support()
                .w(px(280.))
                .max_w_full()
                .max_h(px(140.))
                .overflow_hidden()
                .whitespace_normal()
                .child(label.clone())
        })
        .max_w(px(320.))
        .build(window, cx)
    });
    button
}
