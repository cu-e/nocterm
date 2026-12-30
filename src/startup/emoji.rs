//! Supply a bitmap emoji face on Linux before the first window shapes text.

use gpui_kit::TextSystem;
use std::borrow::Cow;

pub(super) fn install_fallback(text: &TextSystem) -> anyhow::Result<()> {
    // The Cosmic backend excludes COLRv1-only faces that Swash cannot draw.
    if !text
        .all_font_names()
        .iter()
        .any(|name| name == "Noto Color Emoji")
    {
        text.add_fonts(vec![Cow::Borrowed(include_bytes!(
            "../../assets/fonts/NotoColorEmoji.ttf"
        ))])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{RenderGlyphParams, TextRun, WindowTextSystem, font, platform, px};
    use std::sync::Arc;

    #[test]
    fn chat_and_fixed_width_text_render_visible_emoji() -> anyhow::Result<()> {
        let native = platform::current_platform(true).text_system();
        let text = Arc::new(TextSystem::new(native.clone()));
        text.add_fonts(vec![
            Cow::Borrowed(include_bytes!(
                "../../vendor/gpui-pre-wgpu/test-fixtures/fonts/ibm-plex-sans/IBMPlexSans-Regular.ttf"
            )),
            Cow::Borrowed(include_bytes!(
                "../../vendor/gpui-pre-wgpu/test-fixtures/fonts/lilex/Lilex-Regular.ttf"
            )),
        ])?;
        install_fallback(&text)?;
        let window = WindowTextSystem::new(text);
        for (family, width) in [("IBM Plex Sans", None), ("Lilex", Some(px(9.)))] {
            let sample = "Go 🚀";
            let run = TextRun {
                font: font(family),
                len: sample.len(),
                ..Default::default()
            };
            let line = window.shape_line(sample.into(), px(16.), &[run], width);
            let run = line.runs.last().unwrap();
            let rocket = run.glyphs.last().unwrap();
            assert_eq!(rocket.index, "Go ".len());
            assert_ne!(rocket.id.0, 0);
            let params = RenderGlyphParams {
                font_id: run.font_id,
                glyph_id: rocket.id,
                font_size: line.font_size,
                scale_factor: 1.,
                subpixel_variant: Default::default(),
                subpixel_rendering: false,
                is_emoji: rocket.is_emoji,
                dilation: 0,
            };
            let bounds = native.glyph_raster_bounds(&params)?;
            let (_, pixels) = native.rasterize_glyph(&params, bounds)?;
            let channels = if rocket.is_emoji { 4 } else { 1 };
            assert!(
                pixels.chunks_exact(channels).any(|p| p[channels - 1] != 0),
                "{family}"
            );
        }
        Ok(())
    }
}
