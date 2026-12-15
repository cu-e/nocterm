// Modified by Nocterm contributors; see NOCTERM.md. Licensed under Apache-2.0.
//! Dialog motion keeps static forms available for GPUI subtree reuse.
use gpui::{
    Animation, AnimationExt as _, AnyElement, BoxShadow, IntoElement, Pixels, Point, Styled, hsla,
    point, px,
};

pub(super) fn fade(
    element: impl IntoElement + Styled + 'static,
    enabled: bool,
    animation: &Animation,
) -> AnyElement {
    if !enabled {
        return element.into_any_element();
    }
    element
        .with_animation("fade-in", animation.clone(), |this, delta| {
            this.opacity(delta)
        })
        .into_any_element()
}

pub(super) fn position(
    popup: gpui_base::Positioner,
    stationary: bool,
    animation: &Animation,
    origin: Point<Pixels>,
    offset: Pixels,
) -> AnyElement {
    if stationary {
        return popup.into_any_element();
    }
    popup
        .with_animation("slide-down", animation.clone(), move |this, delta| {
            this.position(point(origin.x, origin.y + offset * delta))
        })
        .into_any_element()
}

pub(super) fn shadow(delta: f32) -> Vec<BoxShadow> {
    // This is equivalent to `shadow_xl` with an extra opacity.
    vec![
        BoxShadow {
            color: hsla(0., 0., 0., 0.1 * delta),
            offset: point(px(0.), px(20.)),
            blur_radius: px(25.),
            spread_radius: px(-5.),
            inset: false,
        },
        BoxShadow {
            color: hsla(0., 0., 0., 0.1 * delta),
            offset: point(px(0.), px(8.)),
            blur_radius: px(10.),
            spread_radius: px(-6.),
            inset: false,
        },
    ]
}
