//! How saved connections look where a jump host is chosen or listed: with the
//! server icon the sidebar shows for them.
use crate::{Installed, facts_presentation::FactsPresentation, os::Os, panel::server_icon};
use gpui_kit::{
    AnyElement, App, SharedString, Window,
    component::{ActiveTheme as _, h_flex, select::SelectItem},
    div,
    prelude::*,
};
use nocterm_connections_model::profiles::{Profile, ProfileId};
use std::rc::Rc;

/// A server's icon as the sidebar draws it: its chosen or detected system in
/// its colour, or the generic server icon.
#[derive(Clone, Default)]
pub(in crate::editor) struct ServerBadge {
    presentation: Option<Rc<FactsPresentation>>,
    os: Option<&'static Os>,
    color: Option<SharedString>,
}

impl ServerBadge {
    pub(super) fn of(profile: &Profile, installed: &Installed, cx: &App) -> Self {
        Self {
            presentation: Some(installed.presentation().clone()),
            os: installed.shown_os(profile, cx),
            color: profile.icon_color.clone().map(Into::into),
        }
    }

    pub(super) fn render(&self, cx: &App) -> AnyElement {
        let color = self.color.as_deref();
        let icon = self
            .os
            .zip(self.presentation.as_ref())
            .and_then(|(os, presentation)| presentation.icon_for(os, color));
        server_icon(
            icon,
            color.and_then(crate::os::rgb),
            cx.theme().muted_foreground,
        )
    }
}

/// A saved connection offered as a jump host.
#[derive(Clone)]
pub(in crate::editor) struct ConnectionChoice {
    id: ProfileId,
    title: SharedString,
    badge: ServerBadge,
}

impl ConnectionChoice {
    pub(super) fn new(
        title: SharedString,
        profile: &Profile,
        installed: &Installed,
        cx: &App,
    ) -> Self {
        Self {
            id: profile.id,
            title,
            badge: ServerBadge::of(profile, installed, cx),
        }
    }

    fn labelled(&self, cx: &App) -> AnyElement {
        h_flex()
            .gap_2()
            .min_w_0()
            .items_center()
            .child(self.badge.render(cx))
            .child(div().min_w_0().truncate().child(self.title.clone()))
            .into_any_element()
    }
}

impl SelectItem for ConnectionChoice {
    type Value = ProfileId;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        self.labelled(cx)
    }

    fn value(&self) -> &ProfileId {
        &self.id
    }
}
