//! How a terminal grid looks, resolved from tokens, settings and theme.

use gpui_kit::{App, Hsla, Pixels, Rems, Rgba, SharedString, component::ActiveTheme, px, rems};
use nocterm_design::Color;

use crate::ActiveDesign;

/// Everything a terminal view needs to paint, already resolved: a setting
/// wins over a design token, which wins over the component theme.
#[derive(Clone, Debug, PartialEq)]
pub struct TerminalStyle {
    pub font_family: SharedString,
    pub font_size: Pixels,
    /// Line height as a multiple of the font size.
    pub line_height: f32,
    pub padding: Rems,
    pub show_timestamps: bool,
    pub show_line_numbers: bool,
    pub semantic_highlighting: bool,
    pub gutter_foreground: Color,
    pub foreground: Color,
    pub background: Color,
    pub cursor: Color,
    pub selection: Color,
    /// The sixteen ANSI colours, in index order.
    pub ansi: [Color; 16],
}

impl TerminalStyle {
    pub fn with_settings(settings: &crate::TerminalSettings, cx: &App) -> Self {
        let tokens = cx.design();
        let theme = cx.theme();
        let colors = &tokens.palette(theme.is_dark()).terminal;

        let foreground = colors.foreground.unwrap_or_else(|| color(theme.foreground));
        Self {
            font_family: settings
                .font_family
                .clone()
                .or_else(|| tokens.typography.mono_font.clone())
                .map_or_else(|| theme.mono_font_family.clone(), SharedString::from),
            font_size: px(settings
                .font_size
                .unwrap_or_else(|| tokens.typography.mono_size())),
            line_height: settings
                .line_height
                .unwrap_or(tokens.typography.terminal_line_height),
            padding: rems(tokens.layout.terminal_padding),
            show_timestamps: settings.show_timestamps,
            show_line_numbers: settings.show_line_numbers,
            semantic_highlighting: settings.semantic_highlighting,
            gutter_foreground: color(theme.muted_foreground),
            foreground,
            background: background_color(colors.background, theme.background),
            cursor: colors.cursor.unwrap_or(foreground),
            selection: colors.selection.unwrap_or_else(|| color(theme.selection)),
            ansi: colors.ansi(),
        }
    }
}

/// The terminal background without resolving fonts, foreground or ANSI colours.
/// It depends on the active palette and component theme, not terminal preferences.
pub fn terminal_background(cx: &App) -> Color {
    let theme = cx.theme();
    let colors = &cx.design().palette(theme.is_dark()).terminal;
    background_color(colors.background, theme.background)
}

fn background_color(token: Option<Color>, fallback: Hsla) -> Color {
    token.unwrap_or_else(|| color(fallback))
}

/// A token colour as GPUI paints it.
pub fn hsla(color: Color) -> Hsla {
    Rgba {
        r: f32::from(color.r) / 255.0,
        g: f32::from(color.g) / 255.0,
        b: f32::from(color.b) / 255.0,
        a: f32::from(color.a) / 255.0,
    }
    .into()
}

pub(crate) fn color(hsla: Hsla) -> Color {
    let rgba = Rgba::from(hsla);
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color {
        r: channel(rgba.r),
        g: channel(rgba.g),
        b: channel(rgba.b),
        a: channel(rgba.a),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui_kit::test]
    fn explicit_terminal_style_uses_the_supplied_settings_section(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::init(
                crate::DesignTokens::builtin(),
                (nocterm_store::SettingsConfig::in_memory(Default::default())).install(cx),
                cx,
            );
            let supplied = crate::TerminalSettings {
                font_size: Some(21.),
                show_line_numbers: true,
                ..Default::default()
            };
            let explicit = TerminalStyle::with_settings(&supplied, cx);
            assert_eq!(explicit.font_size, px(21.));
            assert!(explicit.show_line_numbers);
            assert_ne!(
                explicit.font_size,
                TerminalStyle::with_settings(&crate::TerminalSettings::default(), cx).font_size
            );
        });
    }

    #[gpui_kit::test]
    fn direct_background_matches_terminal_style_in_both_palettes_and_fallback(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::init(
                crate::DesignTokens::builtin(),
                nocterm_store::SettingsConfig::in_memory(Default::default()).install(cx),
                cx,
            );
            for mode in [crate::AppearanceMode::Light, crate::AppearanceMode::Dark] {
                for background in [None, Some(Color::rgb(17, 31, 47))] {
                    let mut tokens = crate::DesignTokens::builtin();
                    tokens.light.terminal.background = background;
                    tokens.dark.terminal.background = background;
                    cx.set_global(crate::Design::new(tokens));
                    crate::theme::apply_theme_for(
                        &crate::AppearanceSettings {
                            mode,
                            ..Default::default()
                        },
                        cx,
                    );
                    let settings = crate::TerminalSettings {
                        font_family: Some("Non-default font".into()),
                        font_size: Some(21.),
                        ..Default::default()
                    };
                    let direct = terminal_background(cx);
                    assert_eq!(
                        direct,
                        TerminalStyle::with_settings(&settings, cx).background
                    );
                    assert_eq!(
                        direct,
                        background.unwrap_or_else(|| color(cx.theme().background))
                    );
                }
            }
        });
    }

    #[test]
    fn colours_survive_the_round_trip_through_gpui() {
        for value in [
            Color::rgb(0, 0, 0),
            Color::rgb(255, 255, 255),
            Color::rgb(0xcd, 0x31, 0x31),
            Color {
                r: 9,
                g: 105,
                b: 218,
                a: 0x40,
            },
        ] {
            assert_eq!(color(hsla(value)), value);
        }
    }
}
