//! Package sources and the consent in the modal installation flow.

use gpui_kit::{
    AnyElement, Context, IntoElement, SharedString, TestSupportExt as _,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div,
    prelude::*,
};
use nocterm_ui::form;

use super::{consent_view::consent_dialog, section::UserPluginsSection};

pub(super) fn body(
    section: &UserPluginsSection,
    cx: &mut Context<UserPluginsSection>,
) -> AnyElement {
    let loaded = section.loaded();
    let content = if let Some(consent) = section.consent() {
        consent_dialog(section, consent, cx)
    } else {
        v_flex()
            .gap_3()
            .child(form::note(
                "External plugins come from files. Their publishers are not verified; \
                 review the permissions before installing.",
                cx,
            ))
            .child(install_row(section, loaded, cx))
            .children(dev_banner(section, cx))
            .children(folder_listing(section, loaded, cx))
            .child(
                h_flex().justify_end().child(
                    Button::new("user-install-cancel")
                        .small()
                        .label("Cancel")
                        .on_click(cx.listener(|section, _, window, cx| {
                            section.close_install_dialog(window, cx);
                        })),
                ),
            )
            .into_any_element()
    };
    v_flex()
        .id("user-install-dialog")
        .test_support()
        .w_full()
        .gap_3()
        .child(content)
        .children(section.notice().cloned().map(|notice| {
            div()
                .id("user-notice")
                .aria_label(notice.clone())
                .test_support()
                .child(if section.busy() {
                    form::note(notice, cx)
                } else {
                    form::error_text(notice, cx)
                })
        }))
        .into_any_element()
}

/// Install a plugin from a file and open the plugins folder. In a run that holds the plugins the
/// folder still opens, and the install button says what to do first.
fn install_row(
    section: &UserPluginsSection,
    loaded: bool,
    cx: &mut Context<UserPluginsSection>,
) -> AnyElement {
    let install = Button::new("user-install")
        .small()
        .primary()
        .label("Choose plugin file…")
        .disabled(!loaded || section.busy())
        .on_click(cx.listener(|section, _, window, cx| {
            section.choose_file(window, cx);
        }));
    v_flex()
        .gap_1()
        .child(
            h_flex()
                .id("user-install-row")
                .test_support()
                .gap_2()
                .child(install)
                .child(
                    Button::new("user-open-folder")
                        .small()
                        .ghost()
                        .label("Open plugins folder")
                        .disabled(section.folder().busy())
                        .on_click(cx.listener(|section, _, _, cx| section.open_folder(cx))),
                ),
        )
        .when(section.folder().busy(), |row| {
            row.child(form::note("Reading plugins folder…", cx))
        })
        .when(!loaded, |row| {
            row.child(
                div()
                    .id("user-install-held")
                    .aria_label(
                        "Allow external plugins in Plugins settings and restart Nocterm to install plugins.",
                    )
                    .test_support()
                    .child(form::note(
                        "Allow external plugins in Plugins settings and restart Nocterm to install plugins. \
                         Files you put in the plugins folder are offered here after restart.",
                        cx,
                    )),
            )
        })
        .children(
            section
                .folder()
                .error()
                .cloned()
                .map(|error| {
                    div()
                        .id("user-folder-error")
                        .aria_label(error.clone())
                        .test_support()
                        .child(form::error_text(error, cx))
                }),
        )
        .into_any_element()
}

/// The plugin files in the plugins folder, each with a button that installs it through the
/// consent. Shown only in a run that loads user plugins.
fn folder_listing(
    section: &UserPluginsSection,
    loaded: bool,
    cx: &mut Context<UserPluginsSection>,
) -> Option<AnyElement> {
    let found = section.folder().found();
    if !loaded || found.is_empty() {
        return None;
    }
    let rows = found.iter().enumerate().map(|(index, path)| {
        let name = path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let location = path.to_string_lossy().into_owned();
        h_flex()
            .id(("user-folder-file", index))
            .aria_label(SharedString::from(name.clone()))
            .test_support()
            .w_full()
            .gap_2()
            .child(div().flex_1().min_w_0().truncate().text_sm().child(name))
            .child(
                Button::new(("user-folder-install", index))
                    .small()
                    .outline()
                    .label("Review…")
                    .disabled(section.busy())
                    .on_click(cx.listener(move |section, _, window, cx| {
                        section.begin_install(&location, window, cx);
                    })),
            )
            .into_any_element()
    });
    Some(
        v_flex()
            .id("user-folder")
            .aria_label("In your plugins folder")
            .test_support()
            .w_full()
            .gap_1()
            .child(
                div()
                    .text_sm()
                    .font_semibold()
                    .child("In your plugins folder"),
            )
            .children(rows)
            .into_any_element(),
    )
}

/// The banner of a developer session: the plugin and settings are not saved, and one button
/// loads the file under test through the same consent as any other package.
fn dev_banner(
    section: &UserPluginsSection,
    cx: &mut Context<UserPluginsSection>,
) -> Option<AnyElement> {
    let location = section.dev_location(cx)?;
    let name = std::path::Path::new(&location).file_name().map_or_else(
        || location.clone(),
        |name| name.to_string_lossy().into_owned(),
    );
    Some(
        v_flex()
            .id("user-dev")
            .aria_label("Developer session")
            .test_support()
            .w_full()
            .gap_1()
            .p_3()
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius)
            .child(
                div()
                    .text_sm()
                    .font_semibold()
                    .child("Developer session \u{2014} the plugin and settings are not saved"),
            )
            .child(
                div().child(
                    Button::new("user-dev-load")
                        .small()
                        .outline()
                        .label(format!("Load {name}"))
                        .disabled(section.busy())
                        .on_click(cx.listener(move |section, _, window, cx| {
                            section.begin_install(&location, window, cx);
                        })),
                ),
            )
            .into_any_element(),
    )
}
