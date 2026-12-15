//! Searchable saved connections with the same server icon as the sidebar.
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
pub(crate) struct ServerBadge {
    presentation: Option<Rc<FactsPresentation>>,
    os: Option<&'static Os>,
    color: Option<SharedString>,
}

impl ServerBadge {
    pub(crate) fn of(profile: &Profile, installed: &Installed, cx: &App) -> Self {
        Self {
            presentation: Some(installed.presentation().clone()),
            os: installed.shown_os(profile, cx),
            color: profile.icon_color.clone().map(Into::into),
        }
    }

    pub(crate) fn render(&self, cx: &App) -> AnyElement {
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
pub(crate) struct ConnectionChoice {
    id: ProfileId,
    title: SharedString,
    badge: ServerBadge,
}

impl ConnectionChoice {
    fn new(title: SharedString, profile: &Profile, installed: &Installed, cx: &App) -> Self {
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

pub(crate) fn label(profile: &Profile) -> SharedString {
    format!("{} — {}", profile.name, profile.target).into()
}

/// Keep the same numbering in duplicate titles for a screen reader and in search.
pub(crate) fn choices(
    exclude: Option<ProfileId>,
    installed: &Installed,
    cx: &App,
) -> Vec<ConnectionChoice> {
    let profiles = installed.connections().read(cx).profiles(cx);
    let mut titles = std::collections::HashMap::<SharedString, usize>::new();
    profiles
        .iter()
        .filter(|saved| Some(saved.id) != exclude)
        .map(|saved| {
            let base = label(saved);
            let count = titles.entry(base.clone()).or_default();
            *count += 1;
            let title = if *count == 1 {
                base
            } else {
                format!("{base} ({count})").into()
            };
            ConnectionChoice::new(title, saved, installed, cx)
        })
        .collect()
}
