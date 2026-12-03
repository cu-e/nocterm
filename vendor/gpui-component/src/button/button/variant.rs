// Modified by Nocterm contributors; see NOCTERM.md. Licensed under Apache-2.0.
//! Button variants and their visual state policy.

use crate::{ActiveTheme as _, Colorize as _, Theme};
use gpui::{App, Background, Hsla, transparent_white};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ButtonCustomVariant {
    color: Hsla,
    foreground: Hsla,
    shadow: bool,
    hover: Hsla,
    active: Hsla,
}

pub trait ButtonVariants: Sized {
    fn with_variant(self, variant: ButtonVariant) -> Self;

    /// With the primary style for the Button.
    fn primary(self) -> Self {
        self.with_variant(ButtonVariant::Primary)
    }

    /// With the secondary style for the Button.
    fn secondary(self) -> Self {
        self.with_variant(ButtonVariant::Secondary)
    }

    /// With the danger style for the Button.
    fn danger(self) -> Self {
        self.with_variant(ButtonVariant::Danger)
    }

    /// With the warning style for the Button.
    fn warning(self) -> Self {
        self.with_variant(ButtonVariant::Warning)
    }

    /// With the success style for the Button.
    fn success(self) -> Self {
        self.with_variant(ButtonVariant::Success)
    }

    /// With the info style for the Button.
    fn info(self) -> Self {
        self.with_variant(ButtonVariant::Info)
    }

    /// With the ghost style for the Button.
    fn ghost(self) -> Self {
        self.with_variant(ButtonVariant::Ghost)
    }

    /// With the link style for the Button.
    fn link(self) -> Self {
        self.with_variant(ButtonVariant::Link)
    }

    /// With the text style for the Button, it will no padding look like a normal text.
    fn text(self) -> Self {
        self.with_variant(ButtonVariant::Text)
    }

    /// With the custom style for the Button.
    fn custom(self, style: ButtonCustomVariant) -> Self {
        self.with_variant(ButtonVariant::Custom(style))
    }
}

impl ButtonCustomVariant {
    pub fn new(cx: &App) -> Self {
        Self {
            color: cx.theme().transparent,
            foreground: cx.theme().foreground,
            hover: cx.theme().transparent,
            active: cx.theme().transparent,
            shadow: false,
        }
    }

    /// Set background color, default is transparent.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = color;
        self
    }

    /// Set foreground color, default is theme foreground.
    pub fn foreground(mut self, color: Hsla) -> Self {
        self.foreground = color;
        self
    }

    /// Set hover background color, default is transparent.
    pub fn hover(mut self, color: Hsla) -> Self {
        self.hover = color;
        self
    }

    /// Set active background color, default is transparent.
    pub fn active(mut self, color: Hsla) -> Self {
        self.active = color;
        self
    }

    /// Set shadow, default is false.
    pub fn shadow(mut self, shadow: bool) -> Self {
        self.shadow = shadow;
        self
    }
}

/// The variant of the Button.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum ButtonVariant {
    #[default]
    Default,
    Primary,
    Secondary,
    Danger,
    Info,
    Success,
    Warning,
    Ghost,
    Link,
    Text,
    Custom(ButtonCustomVariant),
}

impl ButtonVariant {
    #[inline]
    pub fn is_link(&self) -> bool {
        matches!(self, Self::Link)
    }

    #[inline]
    pub fn is_text(&self) -> bool {
        matches!(self, Self::Text)
    }

    #[inline]
    pub fn is_ghost(&self) -> bool {
        matches!(self, Self::Ghost)
    }

    #[inline]
    pub(super) fn no_padding(&self) -> bool {
        self.is_link() || self.is_text()
    }

    #[inline]
    pub(super) fn is_default(&self) -> bool {
        matches!(self, Self::Default)
    }
}

pub(super) struct ButtonVariantStyle {
    pub(super) bg: Background,
    pub(super) border: Hsla,
    pub(super) fg: Hsla,
    pub(super) underline: bool,
    pub(super) shadow: bool,
}

#[derive(Clone, Copy)]
enum ButtonStyleState {
    Normal,
    Hovered,
    Active,
}

impl ButtonVariant {
    fn outline_background(&self, state: ButtonStyleState, theme: &Theme) -> Background {
        match (self, state) {
            (Self::Default, ButtonStyleState::Normal) => theme.input_background().into(),
            (Self::Default, ButtonStyleState::Hovered) => {
                theme.input.mix_oklab(theme.transparent, 0.5).into()
            }
            (Self::Default, ButtonStyleState::Active) => {
                theme.input.mix_oklab(theme.transparent, 0.7).into()
            }
            (Self::Primary, ButtonStyleState::Normal) => {
                theme.tokens.primary.background.opacity(0.1)
            }
            (Self::Primary, ButtonStyleState::Hovered) => {
                theme.tokens.primary_hover.background.opacity(0.2)
            }
            (Self::Primary, ButtonStyleState::Active) => {
                theme.tokens.primary_active.background.opacity(0.4)
            }
            (Self::Secondary, ButtonStyleState::Normal) => {
                theme.tokens.secondary.background.opacity(0.1)
            }
            (Self::Secondary, ButtonStyleState::Hovered) => {
                theme.tokens.secondary_hover.background.opacity(0.2)
            }
            (Self::Secondary, ButtonStyleState::Active) => {
                theme.tokens.secondary_active.background.opacity(0.4)
            }
            (Self::Danger, ButtonStyleState::Normal) => theme.tokens.danger.background.opacity(0.1),
            (Self::Danger, ButtonStyleState::Hovered) => {
                theme.tokens.danger_hover.background.opacity(0.2)
            }
            (Self::Danger, ButtonStyleState::Active) => {
                theme.tokens.danger_active.background.opacity(0.4)
            }
            (Self::Warning, ButtonStyleState::Normal) => {
                theme.tokens.warning.background.opacity(0.1)
            }
            (Self::Warning, ButtonStyleState::Hovered) => {
                theme.tokens.warning_hover.background.opacity(0.2)
            }
            (Self::Warning, ButtonStyleState::Active) => {
                theme.tokens.warning_active.background.opacity(0.4)
            }
            (Self::Success, ButtonStyleState::Normal) => {
                theme.tokens.success.background.opacity(0.1)
            }
            (Self::Success, ButtonStyleState::Hovered) => {
                theme.tokens.success_hover.background.opacity(0.2)
            }
            (Self::Success, ButtonStyleState::Active) => {
                theme.tokens.success_active.background.opacity(0.4)
            }
            (Self::Info, ButtonStyleState::Normal) => theme.tokens.info.background.opacity(0.1),
            (Self::Info, ButtonStyleState::Hovered) => {
                theme.tokens.info_hover.background.opacity(0.2)
            }
            (Self::Info, ButtonStyleState::Active) => {
                theme.tokens.info_active.background.opacity(0.4)
            }
            (Self::Ghost | Self::Link | Self::Text, _) => theme.transparent.into(),
            (Self::Custom(colors), _) => colors.color.mix_oklab(theme.transparent, 0.2).into(),
        }
    }

    fn bg_color(&self, outline: bool, theme: &Theme) -> Background {
        if outline {
            return self.outline_background(ButtonStyleState::Normal, theme);
        }

        match self {
            Self::Default => theme.tokens.button.into(),
            Self::Primary => theme.tokens.button_primary.into(),
            Self::Secondary => theme.tokens.button_secondary.into(),
            Self::Danger => theme.tokens.button_danger.into(),
            Self::Warning => theme.tokens.button_warning.into(),
            Self::Success => theme.tokens.button_success.into(),
            Self::Info => theme.tokens.button_info.into(),
            Self::Ghost | Self::Link | Self::Text => theme.transparent.into(),
            Self::Custom(colors) => colors.color.mix_oklab(theme.transparent, 0.2).into(),
        }
    }

    fn text_color(&self, outline: bool, theme: &Theme) -> Hsla {
        match self {
            Self::Default => theme.button_foreground,
            Self::Primary => {
                if outline {
                    theme.primary
                } else {
                    theme.button_primary_foreground
                }
            }
            Self::Secondary => {
                if outline {
                    theme.secondary_foreground
                } else {
                    theme.button_secondary_foreground
                }
            }
            Self::Ghost => theme.secondary_foreground,
            Self::Danger => {
                if outline {
                    theme.danger
                } else {
                    theme.button_danger_foreground
                }
            }
            Self::Warning => {
                if outline {
                    theme.warning
                } else {
                    theme.button_warning_foreground
                }
            }
            Self::Success => {
                if outline {
                    theme.success
                } else {
                    theme.button_success_foreground
                }
            }
            Self::Info => {
                if outline {
                    theme.info
                } else {
                    theme.button_info_foreground
                }
            }
            Self::Link => theme.link,
            Self::Text => theme.foreground.opacity(0.9),
            Self::Custom(colors) => colors.foreground,
        }
    }

    fn border_color(&self, outline: bool, theme: &Theme) -> Hsla {
        match self {
            Self::Default => theme.input,
            Self::Secondary => theme.border,
            Self::Primary => theme.primary,
            Self::Danger => {
                if outline {
                    theme.danger.mix_oklab(transparent_white(), 0.4)
                } else {
                    theme.button_danger
                }
            }
            Self::Info => {
                if outline {
                    theme.info.mix_oklab(transparent_white(), 0.4)
                } else {
                    theme.button_info
                }
            }
            Self::Warning => {
                if outline {
                    theme.warning.mix_oklab(transparent_white(), 0.4)
                } else {
                    theme.button_warning
                }
            }
            Self::Success => {
                if outline {
                    theme.success.mix_oklab(transparent_white(), 0.4)
                } else {
                    theme.button_success
                }
            }
            Self::Ghost | Self::Link | Self::Text => theme.transparent,
            Self::Custom(colors) => {
                if outline {
                    colors.color.mix_oklab(transparent_white(), 0.4)
                } else {
                    colors.color
                }
            }
        }
    }

    fn underline(&self, _: &Theme) -> bool {
        match self {
            Self::Link => true,
            _ => false,
        }
    }

    fn shadow(&self, _outline: bool, _: &Theme) -> bool {
        match self {
            Self::Custom(c) => c.shadow,
            _ => false,
        }
    }

    pub(super) fn normal(&self, outline: bool, theme: &Theme) -> ButtonVariantStyle {
        let bg = self.bg_color(outline, theme);
        let border = self.border_color(outline, theme);
        let fg = self.text_color(outline, theme);
        let underline = self.underline(theme);
        let shadow = self.shadow(outline, theme);

        ButtonVariantStyle {
            bg,
            border,
            fg,
            underline,
            shadow,
        }
    }

    pub(super) fn hovered(&self, outline: bool, theme: &Theme) -> ButtonVariantStyle {
        let bg: Background = match self {
            Self::Default => {
                if outline {
                    self.outline_background(ButtonStyleState::Hovered, theme)
                } else {
                    theme.tokens.button_hover.into()
                }
            }
            Self::Primary => {
                if outline {
                    self.outline_background(ButtonStyleState::Hovered, theme)
                } else {
                    theme.tokens.button_primary_hover.into()
                }
            }
            Self::Secondary => {
                if outline {
                    self.outline_background(ButtonStyleState::Hovered, theme)
                } else {
                    theme.tokens.button_secondary_hover.into()
                }
            }
            Self::Danger => {
                if outline {
                    self.outline_background(ButtonStyleState::Hovered, theme)
                } else {
                    theme.tokens.button_danger_hover.into()
                }
            }
            Self::Warning => {
                if outline {
                    self.outline_background(ButtonStyleState::Hovered, theme)
                } else {
                    theme.tokens.button_warning_hover.into()
                }
            }
            Self::Success => {
                if outline {
                    self.outline_background(ButtonStyleState::Hovered, theme)
                } else {
                    theme.tokens.button_success_hover.into()
                }
            }
            Self::Info => {
                if outline {
                    self.outline_background(ButtonStyleState::Hovered, theme)
                } else {
                    theme.tokens.button_info_hover.into()
                }
            }
            Self::Custom(colors) => colors.hover.into(),
            Self::Ghost => {
                let accent: Background = theme.tokens.accent.into();
                if theme.mode.is_dark() {
                    accent.opacity(0.5)
                } else {
                    accent
                }
            }
            Self::Link => theme.transparent.into(),
            Self::Text => theme.transparent.into(),
        };

        let border = self.border_color(outline, theme);
        let fg = match self {
            Self::Link => theme.link_hover,
            Self::Text => theme.foreground,
            Self::Ghost => theme.accent_foreground,
            _ => self.text_color(outline, theme),
        };

        let underline = self.underline(theme);
        let shadow = self.shadow(outline, theme);

        ButtonVariantStyle {
            bg,
            border,
            fg,
            underline,
            shadow,
        }
    }

    pub(super) fn active(&self, outline: bool, theme: &Theme) -> ButtonVariantStyle {
        let bg = match self {
            Self::Default => {
                if outline {
                    self.outline_background(ButtonStyleState::Active, theme)
                } else {
                    theme.tokens.button_active.into()
                }
            }
            Self::Primary => {
                if outline {
                    self.outline_background(ButtonStyleState::Active, theme)
                } else {
                    theme.tokens.button_primary_active.into()
                }
            }
            Self::Secondary => {
                if outline {
                    self.outline_background(ButtonStyleState::Active, theme)
                } else {
                    theme.tokens.button_secondary_active.into()
                }
            }
            Self::Ghost => theme.tokens.button_active.into(),
            Self::Danger => {
                if outline {
                    self.outline_background(ButtonStyleState::Active, theme)
                } else {
                    theme.tokens.button_danger_active.into()
                }
            }
            Self::Warning => {
                if outline {
                    self.outline_background(ButtonStyleState::Active, theme)
                } else {
                    theme.tokens.button_warning_active.into()
                }
            }
            Self::Success => {
                if outline {
                    self.outline_background(ButtonStyleState::Active, theme)
                } else {
                    theme.tokens.button_success_active.into()
                }
            }
            Self::Info => {
                if outline {
                    self.outline_background(ButtonStyleState::Active, theme)
                } else {
                    theme.tokens.button_info_active.into()
                }
            }
            Self::Custom(colors) => colors.active.into(),
            Self::Link => theme.transparent.into(),
            Self::Text => theme.transparent.into(),
        };
        let border = self.border_color(outline, theme);
        let fg = match self {
            Self::Link => theme.link_active,
            Self::Text => theme.foreground.opacity(0.7),
            _ => self.text_color(outline, theme),
        };
        let underline = self.underline(theme);
        let shadow = self.shadow(outline, theme);

        ButtonVariantStyle {
            bg,
            border,
            fg,
            underline,
            shadow,
        }
    }

    pub(super) fn selected(&self, outline: bool, theme: &Theme) -> ButtonVariantStyle {
        if outline {
            let active_style = self.active(outline, theme);

            return ButtonVariantStyle {
                fg: self.text_color(outline, theme),
                ..active_style
            };
        }

        let bg = match self {
            Self::Default => theme.tokens.button_active.into(),
            Self::Primary => theme.tokens.button_primary_active.into(),
            Self::Secondary => theme.tokens.button_secondary_active.into(),
            Self::Ghost => theme.tokens.secondary_active.into(),
            Self::Danger => theme.tokens.button_danger_active.into(),
            Self::Warning => theme.tokens.button_warning_active.into(),
            Self::Success => theme.tokens.button_success_active.into(),
            Self::Info => theme.tokens.button_info_active.into(),
            Self::Link => theme.transparent.into(),
            Self::Text => theme.transparent.into(),
            Self::Custom(colors) => colors.active.into(),
        };

        let border = self.border_color(outline, theme);
        let fg = match self {
            Self::Link => theme.link_active,
            Self::Text => theme.foreground.opacity(0.7),
            _ => self.text_color(false, theme),
        };
        let underline = self.underline(theme);
        let shadow = self.shadow(outline, theme);

        ButtonVariantStyle {
            bg,
            border,
            fg,
            underline,
            shadow,
        }
    }

    pub(super) fn disabled(&self, outline: bool, theme: &Theme) -> ButtonVariantStyle {
        let bg = match self {
            Self::Default | Self::Link | Self::Ghost | Self::Text => theme.transparent.into(),
            Self::Primary => theme.tokens.button_primary.background.opacity(0.15),
            Self::Danger => theme.tokens.button_danger.background.opacity(0.15),
            Self::Warning => theme.tokens.button_warning.background.opacity(0.15),
            Self::Success => theme.tokens.button_success.background.opacity(0.15),
            Self::Info => theme.tokens.button_info.background.opacity(0.15),
            Self::Secondary => theme.tokens.button_secondary.background.opacity(1.5),
            Self::Custom(style) => style.color.opacity(0.15).into(),
        };
        let fg = theme.muted_foreground.opacity(0.5);
        let (bg, border) = if outline {
            (
                self.outline_background(ButtonStyleState::Normal, theme)
                    .opacity(0.5),
                self.border_color(true, theme).opacity(0.5),
            )
        } else if let Self::Default = self {
            (
                theme.input_background().opacity(0.5).into(),
                theme.input.opacity(0.5),
            )
        } else {
            let border = match self {
                Self::Primary => theme.button_primary.opacity(0.15),
                Self::Secondary => theme.button_secondary.opacity(1.5),
                Self::Danger => theme.button_danger.opacity(0.15),
                Self::Warning => theme.button_warning.opacity(0.15),
                Self::Success => theme.button_success.opacity(0.15),
                Self::Info => theme.button_info.opacity(0.15),
                Self::Custom(style) => style.color.opacity(0.15),
                Self::Default | Self::Link | Self::Ghost | Self::Text => theme.transparent,
            };
            (bg, border)
        };

        let underline = self.underline(theme);
        let shadow = false;

        ButtonVariantStyle {
            bg,
            border,
            fg,
            underline,
            shadow,
        }
    }
}
