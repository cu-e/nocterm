//! Text positions in drafts and queued prompts, before dispatch as ordered content.
use crate::model::content::Content;

/// Unicode OBJECT REPLACEMENT CHARACTER, one per embedded picture in reading order.
pub const INLINE_IMAGE: char = '\u{fffc}';

/// Earlier clients stored images separately. Never partially bind a malformed sequence.
pub fn inline_images(text: &str, count: usize) -> bool {
    count != 0 && text.matches(INLINE_IMAGE).count() == count
}

/// Image formats shared by the composer and hub clients.
pub fn inline_mime(mime: &str) -> bool {
    matches!(
        mime,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp"
    )
}

/// A restored hub message may have a named image reference in place of its original.
pub fn is_picture(part: &Content) -> bool {
    match part {
        Content::Image(_) => true,
        Content::ResourceReference(link) => link.mime_type.as_deref().is_some_and(inline_mime),
        _ => false,
    }
}

/// Expand the queue representation into the same blocks for transcript and provider.
/// File links retain their position after the text and all inline pictures.
pub fn prompt_content(text: String, attachments: Vec<Content>) -> Vec<Content> {
    let count = attachments.iter().filter(|part| is_picture(part)).count();
    if !inline_images(&text, count) {
        let mut blocks = Vec::with_capacity(1 + attachments.len());
        blocks.push(Content::text(text));
        blocks.extend(attachments);
        return blocks;
    }
    let mut blocks = Vec::with_capacity(1 + count + attachments.len());
    let mut segments = text.split(INLINE_IMAGE);
    let mut files = Vec::new();
    for attachment in attachments {
        if is_picture(&attachment) {
            if let Some(segment) = segments.next().filter(|s| !s.is_empty()) {
                blocks.push(Content::text(segment));
            }
            blocks.push(attachment);
        } else {
            files.push(attachment);
        }
    }
    if let Some(segment) = segments.next().filter(|s| !s.is_empty()) {
        blocks.push(Content::text(segment));
    }
    blocks.extend(files);
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::content::Image;

    fn picture(name: &str) -> Content {
        Content::Image(Image::new(name, "image/png"))
    }

    #[test]
    fn inline_images_preserve_leading_adjacent_and_trailing_positions() {
        let images = vec![
            picture("a"),
            picture("b"),
            picture("c"),
            Content::text("file"),
        ];
        let parts = prompt_content("\u{fffc}\u{fffc}после 🐱\u{fffc}".into(), images);
        assert_eq!(
            parts,
            [
                picture("a"),
                picture("b"),
                Content::text("после 🐱"),
                picture("c"),
                Content::text("file")
            ]
        );
    }

    #[test]
    fn legacy_or_mismatched_prompts_never_drop_text_or_images() {
        for text in ["old", "old\u{fffc}"] {
            let parts = prompt_content(text.into(), vec![picture("a"), picture("b")]);
            assert_eq!(parts, [Content::text(text), picture("a"), picture("b")]);
        }
    }
}
