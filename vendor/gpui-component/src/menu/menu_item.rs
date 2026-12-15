// Modified by Nocterm contributors; see NOCTERM.md. Licensed under Apache-2.0.
use crate::{ActiveTheme, Disableable, StyledExt, h_flex};
use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement, IntoElement, MouseButton,
    ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    StyleRefinement, Styled, Window, prelude::FluentBuilder as _,
};
use gpui_base::TestSupportExt as _;
use smallvec::SmallVec;

#[derive(IntoElement)]
pub(crate) struct MenuItemElement {
    id: ElementId,
    group_name: SharedString,
    aria_label: Option<SharedString>,
    style: StyleRefinement,
    disabled: bool,
    selected: bool,
    on_click: Option<Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>>,
    on_hover: Option<Box<dyn Fn(&bool, &mut Window, &mut App) + 'static>>,
    children: SmallVec<[AnyElement; 2]>,
}

impl MenuItemElement {
    /// Create a new MenuItem with the given ID and group name.
    pub(crate) fn new(id: impl Into<ElementId>, group_name: impl Into<SharedString>) -> Self {
        let id: ElementId = id.into();
        Self {
            id: id.clone(),
            group_name: group_name.into(),
            aria_label: None,
            style: StyleRefinement::default(),
            disabled: false,
            selected: false,
            on_click: None,
            on_hover: None,
            children: SmallVec::new(),
        }
    }

    /// Set ListItem as the selected item style.
    pub(crate) fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Set the accessible label for the menu item.
    pub(crate) fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    /// Set the disabled state of the MenuItem.
    pub(crate) fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Set a handler for when the MenuItem is clicked.
    pub(crate) fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    /// Set a handler for when the mouse enters the MenuItem.
    #[allow(unused)]
    pub fn on_hover(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Some(Box::new(handler));
        self
    }
}

impl Disableable for MenuItemElement {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Styled for MenuItemElement {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for MenuItemElement {
    fn extend(&mut self, elements: impl IntoIterator<Item = gpui::AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for MenuItemElement {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::MenuItem)
            .when_some(self.aria_label, |this, label| this.aria_label(label))
            .aria_selected(self.selected)
            .group(&self.group_name)
            .gap_x_1()
            .py_1()
            .px_2()
            .text_base()
            .text_color(cx.theme().foreground)
            .relative()
            .items_center()
            .justify_between()
            .refine_style(&self.style)
            .when_some(self.on_hover, |this, on_hover| {
                this.on_hover(move |hovered, window, cx| (on_hover)(hovered, window, cx))
            })
            .when(!self.disabled, |this| {
                let theme = cx.theme();
                let accent = theme.tokens.accent.background;
                // Some themes use the same solid fill for accents and popovers.
                // Let the surface show through a tint, preserving custom gradients.
                let highlight = if accent.as_solid() == Some(theme.popover) {
                    theme.popover_foreground.opacity(0.16).into()
                } else {
                    accent
                };
                this.group_hover(self.group_name, |this| {
                    this.bg(highlight).text_color(theme.accent_foreground)
                })
                .when(self.selected, |this| {
                    this.bg(highlight).text_color(theme.accent_foreground)
                })
                .when_some(self.on_click, |this, on_click| {
                    this.on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(on_click)
                })
            })
            .when(self.disabled, |this| {
                this.text_color(cx.theme().muted_foreground)
            })
            .children(self.children)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Theme,
        menu::{PopupMenu, PopupMenuItem},
    };
    use gpui::{point, px, rgb};

    #[gpui::test]
    fn hover_highlights_enabled_rows_even_when_the_accent_matches_the_menu(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, cx| {
            PopupMenu::new(cx)
                .item(PopupMenuItem::new("Paste"))
                .item(PopupMenuItem::new("Cut").disabled(true))
        });

        for (surface, foreground, accent) in [
            (0x2a2a2d, 0xefeeea, 0x2a2a2d),
            (0xe9e6df, 0x161616, 0xe9e6df),
            (0x2a2a2d, 0xefeeea, 0x493e64),
        ] {
            let highlight = cx.update(|window, cx| {
                Theme::update(cx, |theme| {
                    theme.popover = rgb(surface).into();
                    theme.popover_foreground = rgb(foreground).into();
                    theme.accent = rgb(accent).into();
                });
                window.draw(cx).clear(cx);
                if surface == accent {
                    cx.theme().popover_foreground.opacity(0.16)
                } else {
                    cx.theme().accent
                }
            });
            for (y, expected) in [(17., true), (45., false), (1., false)] {
                cx.simulate_mouse_move(point(px(30.), px(y)), None, Default::default());
                cx.run_until_parked();
                cx.update(|window, cx| {
                    window.draw(cx).clear(cx);
                    let painted = window
                        .painted_quads()
                        .iter()
                        .any(|quad| quad.background.as_solid() == Some(highlight));
                    assert_eq!(
                        painted, expected,
                        "surface={surface:x} accent={accent:x} y={y}"
                    );
                });
            }
        }
    }

    #[gpui::test]
    fn aria_label_sets_accessible_name(_cx: &mut gpui::TestAppContext) {
        let item = MenuItemElement::new("open", "menu").aria_label("Open");

        assert_eq!(item.aria_label, Some("Open".into()));
    }
}
