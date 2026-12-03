// Moved by Nocterm contributors; see NOCTERM.md. Licensed under Apache-2.0.
//! Geometry and color rules for tab variants.

use crate::{ActiveTheme as _, Size, Theme};
use gpui::{App, Background, Edges, Hsla, Pixels, px};

use super::TabVariant;

impl TabVariant {
    pub(super) fn height(&self, size: Size) -> Pixels {
        match size {
            Size::XSmall => match self {
                TabVariant::Underline => px(26.),
                TabVariant::Floating => px(20.),
                _ => px(20.),
            },
            Size::Small => match self {
                TabVariant::Underline => px(30.),
                TabVariant::Floating => px(22.),
                _ => px(24.),
            },
            Size::Large => match self {
                TabVariant::Underline => px(44.),
                TabVariant::Floating => px(30.),
                _ => px(36.),
            },
            _ => match self {
                TabVariant::Underline => px(36.),
                TabVariant::Floating => px(24.),
                _ => px(32.),
            },
        }
    }

    pub(in crate::tab) fn inner_height(&self, size: Size) -> Pixels {
        match size {
            Size::XSmall => match self {
                TabVariant::Floating => px(20.),
                TabVariant::Tab | TabVariant::Outline | TabVariant::Pill => px(18.),
                TabVariant::Segmented => px(16.),
                TabVariant::Underline => px(20.),
            },
            Size::Small => match self {
                TabVariant::Floating => px(22.),
                TabVariant::Tab | TabVariant::Outline | TabVariant::Pill => px(22.),
                TabVariant::Segmented => px(18.),
                TabVariant::Underline => px(22.),
            },
            Size::Large => match self {
                TabVariant::Floating => px(30.),
                TabVariant::Tab | TabVariant::Outline | TabVariant::Pill => px(36.),
                TabVariant::Segmented => px(28.),
                TabVariant::Underline => px(32.),
            },
            _ => match self {
                TabVariant::Floating => px(24.),
                TabVariant::Tab => px(30.),
                TabVariant::Outline | TabVariant::Pill => px(26.),
                TabVariant::Segmented => px(24.),
                TabVariant::Underline => px(26.),
            },
        }
    }

    /// Default px(12) to match a dock tab bar's px_3
    pub(super) fn inner_paddings(&self, size: Size) -> Edges<Pixels> {
        let mut padding_x = match size {
            Size::XSmall => px(8.),
            Size::Small => px(10.),
            Size::Large => px(16.),
            _ => px(12.),
        };

        if matches!(self, TabVariant::Underline) {
            padding_x = px(0.);
        }

        Edges {
            left: padding_x,
            right: padding_x,
            ..Default::default()
        }
    }

    pub(super) fn inner_margins(&self, size: Size) -> Edges<Pixels> {
        match size {
            Size::XSmall => match self {
                TabVariant::Underline => Edges {
                    top: px(1.),
                    bottom: px(2.),
                    ..Default::default()
                },
                _ => Edges::all(px(0.)),
            },
            Size::Small => match self {
                TabVariant::Underline => Edges {
                    top: px(2.),
                    bottom: px(3.),
                    ..Default::default()
                },
                _ => Edges::all(px(0.)),
            },
            Size::Large => match self {
                TabVariant::Underline => Edges {
                    top: px(5.),
                    bottom: px(6.),
                    ..Default::default()
                },
                _ => Edges::all(px(0.)),
            },
            _ => match self {
                TabVariant::Underline => Edges {
                    top: px(3.),
                    bottom: px(4.),
                    ..Default::default()
                },
                _ => Edges::all(px(0.)),
            },
        }
    }

    pub(super) fn normal(&self, theme: &Theme) -> TabStyle {
        match self {
            TabVariant::Tab => TabStyle {
                fg: theme.tab_foreground,
                bg: theme.transparent.into(),
                borders: Edges {
                    left: px(1.),
                    right: px(1.),
                    ..Default::default()
                },
                border_color: theme.transparent,
                ..Default::default()
            },
            TabVariant::Outline => TabStyle {
                fg: theme.tab_foreground,
                bg: theme.transparent.into(),
                borders: Edges::all(px(1.)),
                border_color: theme.border,
                ..Default::default()
            },
            TabVariant::Pill => TabStyle {
                fg: theme.foreground,
                bg: theme.transparent.into(),
                ..Default::default()
            },
            TabVariant::Floating => TabStyle {
                fg: theme.tab_foreground,
                bg: theme.transparent.into(),
                ..Default::default()
            },
            TabVariant::Segmented => TabStyle {
                fg: theme.tab_foreground,
                bg: theme.transparent.into(),
                ..Default::default()
            },
            TabVariant::Underline => TabStyle {
                fg: theme.tab_foreground,
                bg: theme.transparent.into(),
                inner_bg: theme.transparent.into(),
                borders: Edges {
                    bottom: px(2.),
                    ..Default::default()
                },
                border_color: theme.transparent,
                ..Default::default()
            },
        }
    }

    pub(super) fn hovered(&self, selected: bool, theme: &Theme) -> TabStyle {
        match self {
            TabVariant::Tab => TabStyle {
                fg: theme.tab_active_foreground,
                bg: theme.transparent.into(),
                borders: Edges {
                    left: px(1.),
                    right: px(1.),
                    ..Default::default()
                },
                border_color: theme.transparent,
                ..Default::default()
            },
            TabVariant::Outline => TabStyle {
                fg: theme.secondary_foreground,
                bg: theme.tokens.secondary_hover.into(),
                borders: Edges::all(px(1.)),
                border_color: theme.border,
                ..Default::default()
            },
            TabVariant::Pill => TabStyle {
                fg: theme.secondary_foreground,
                bg: theme.tokens.secondary.into(),
                ..Default::default()
            },
            TabVariant::Floating => TabStyle {
                fg: theme.tab_active_foreground,
                bg: theme.secondary.opacity(0.5).into(),
                ..Default::default()
            },
            TabVariant::Segmented => TabStyle {
                fg: theme.tab_active_foreground,
                bg: theme.transparent.into(),
                inner_bg: if selected {
                    theme.tokens.background.into()
                } else {
                    theme.transparent.into()
                },
                ..Default::default()
            },
            TabVariant::Underline => TabStyle {
                fg: theme.tab_active_foreground,
                bg: theme.transparent.into(),
                inner_bg: theme.transparent.into(),
                borders: Edges {
                    bottom: px(2.),
                    ..Default::default()
                },
                border_color: theme.transparent,
                ..Default::default()
            },
        }
    }

    pub(super) fn selected(&self, theme: &Theme) -> TabStyle {
        match self {
            TabVariant::Tab => TabStyle {
                fg: theme.tab_active_foreground,
                bg: theme.tokens.tab_active.into(),
                borders: Edges {
                    left: px(1.),
                    right: px(1.),
                    ..Default::default()
                },
                border_color: theme.border,
                ..Default::default()
            },
            TabVariant::Outline => TabStyle {
                fg: theme.primary,
                bg: theme.transparent.into(),
                borders: Edges::all(px(1.)),
                border_color: theme.primary,
                ..Default::default()
            },
            TabVariant::Pill => TabStyle {
                fg: theme.primary_foreground,
                bg: theme.tokens.primary.into(),
                ..Default::default()
            },
            TabVariant::Floating => TabStyle {
                fg: theme.tab_active_foreground,
                bg: theme.tokens.secondary.into(),
                ..Default::default()
            },
            TabVariant::Segmented => TabStyle {
                fg: theme.tab_active_foreground,
                bg: theme.transparent.into(),
                inner_bg: theme.tokens.background.into(),
                shadow: true,
                ..Default::default()
            },
            TabVariant::Underline => TabStyle {
                fg: theme.tab_active_foreground,
                bg: theme.transparent.into(),
                borders: Edges {
                    bottom: px(2.),
                    ..Default::default()
                },
                border_color: theme.primary,
                ..Default::default()
            },
        }
    }

    pub(super) fn disabled(&self, selected: bool, theme: &Theme) -> TabStyle {
        match self {
            TabVariant::Tab => TabStyle {
                fg: theme.muted_foreground,
                bg: theme.transparent.into(),
                border_color: if selected {
                    theme.border
                } else {
                    theme.transparent
                },
                borders: Edges {
                    left: px(1.),
                    right: px(1.),
                    ..Default::default()
                },
                ..Default::default()
            },
            TabVariant::Outline => TabStyle {
                fg: theme.muted_foreground,
                bg: theme.transparent.into(),
                borders: Edges::all(px(1.)),
                border_color: if selected {
                    theme.primary
                } else {
                    theme.border
                },
                ..Default::default()
            },
            TabVariant::Pill => TabStyle {
                fg: if selected {
                    theme.primary_foreground.opacity(0.5)
                } else {
                    theme.muted_foreground
                },
                bg: if selected {
                    theme.primary.opacity(0.5).into()
                } else {
                    theme.transparent.into()
                },
                ..Default::default()
            },
            TabVariant::Floating => TabStyle {
                fg: theme.muted_foreground,
                bg: if selected {
                    theme.secondary.opacity(0.5).into()
                } else {
                    theme.transparent.into()
                },
                ..Default::default()
            },
            TabVariant::Segmented => TabStyle {
                fg: theme.muted_foreground,
                bg: theme.tokens.tab_bar.into(),
                inner_bg: if selected {
                    theme.tokens.background.into()
                } else {
                    theme.transparent.into()
                },
                ..Default::default()
            },
            TabVariant::Underline => TabStyle {
                fg: theme.muted_foreground,
                bg: theme.transparent.into(),
                border_color: if selected {
                    theme.border
                } else {
                    theme.transparent
                },
                borders: Edges {
                    bottom: px(2.),
                    ..Default::default()
                },
                ..Default::default()
            },
        }
    }

    pub(in crate::tab) fn tab_bar_radius(&self, size: Size, cx: &App) -> Pixels {
        if *self != TabVariant::Segmented {
            return px(0.);
        }

        match size {
            Size::XSmall | Size::Small => cx.theme().radius,
            Size::Large => cx.theme().radius_lg,
            _ => cx.theme().radius_lg,
        }
    }

    pub(in crate::tab) fn radius(&self, size: Size, cx: &App) -> Pixels {
        match self {
            TabVariant::Outline | TabVariant::Pill => cx.theme().radius_full(),
            // Concentric with the card the bar sits on: the bar's padding and
            // the card's outline lie between the two curves.
            TabVariant::Floating => crate::floating::FloatingCards::get(cx)
                .map(|cards| cards.inner_radius(FLOATING_BAR_PADDING + px(1.), px(4.)))
                .unwrap_or(cx.theme().radius),
            TabVariant::Segmented => match size {
                Size::XSmall | Size::Small => cx.theme().radius,
                Size::Large => cx.theme().radius_lg,
                _ => cx.theme().radius_lg,
            },
            _ => px(0.),
        }
    }

    pub(in crate::tab) fn inner_radius(&self, size: Size, cx: &App) -> Pixels {
        match self {
            // The inset the active pill sits at, taken off the bar's own radius
            // so the two curves stay concentric. Floored at zero: a square bar
            // has nothing to inset from.
            TabVariant::Segmented => match size {
                Size::Large => (self.tab_bar_radius(size, cx) - px(3.)).max(px(0.)),
                _ => (self.tab_bar_radius(size, cx) - px(2.)).max(px(0.)),
            },
            _ => px(0.),
        }
    }
}

/// The space a floating tab bar leaves around its tabs. With the default tab
/// height the bar is 32px, the height of the classic tab bar.
pub(in crate::tab) const FLOATING_BAR_PADDING: Pixels = px(4.);

#[derive(Clone, Copy)]
pub(super) struct TabStyle {
    pub(super) borders: Edges<Pixels>,
    pub(super) border_color: Hsla,
    pub(super) bg: Background,
    pub(super) fg: Hsla,
    pub(super) shadow: bool,
    pub(super) inner_bg: Background,
}

impl Default for TabStyle {
    fn default() -> Self {
        TabStyle {
            borders: Edges::all(px(0.)),
            border_color: gpui::transparent_white(),
            bg: gpui::transparent_white().into(),
            fg: gpui::transparent_white(),
            shadow: false,
            inner_bg: gpui::transparent_white().into(),
        }
    }
}
