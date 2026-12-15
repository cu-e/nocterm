//! Bounded settings form presentation and its variable-height rule rows.
use super::*;
use gpui_kit::{TestSupportExt as _, list};

impl Render for ExplorerPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("explorer-settings-list")
            .test_support()
            .size_full()
            .min_h_0()
            .relative()
            .track_focus(&self.focus)
            .child(
                list(
                    self.list.scroll(),
                    cx.processor(|page, index, window, cx| {
                        page.prepare_program(index, window, cx);
                        render_item(page, index, cx)
                    }),
                )
                .size_full(),
            )
            .child(form::list_wheel_overlay(self.list.scroll()))
    }
}

fn render_item(view: &ExplorerPage, index: usize, cx: &mut Context<ExplorerPage>) -> AnyElement {
    let content = match index {
        0 => render_header(view, cx),
        i if i == view.rules + 1 => render_footer(view, cx),
        i => view.rule(i - 1, cx),
    };
    div()
        .w_full()
        .track_focus(view.list.focus(index))
        .when(index > 1, |row| {
            row.border_t_1()
                .border_color(cx.theme().border.opacity(0.5))
        })
        .child(content)
        .into_any_element()
}

fn render_header(view: &ExplorerPage, cx: &mut Context<ExplorerPage>) -> AnyElement {
    let explorer = explorer(&view.settings, cx);
    v_flex()
        .w_full()
        .child(form::page_header(
            "Explorer",
            Some("Folder sizes and the programs that open files.".into()),
            cx,
        ))
        .child(render_statistics(view, &explorer, cx))
        .child(render_open(view, &explorer, cx))
        .child(form::section("File types", [], cx))
        .into_any_element()
}

fn render_statistics(
    view: &ExplorerPage,
    explorer: &ExplorerSettings,
    cx: &mut Context<ExplorerPage>,
) -> AnyElement {
    let indexing = &explorer.indexing;
    let statistics = vec![
        form::row(
            "Count local folders",
            "Count the files and the size of the folder shown on this computer.",
            switch(
                "explorer-index-local",
                indexing.local,
                |s, on| s.indexing.local = on,
                cx,
            ),
            cx,
        ),
        form::row(
            "Count remote folders",
            "Count the files and the size of the folder shown on a server, over SFTP.",
            switch(
                "explorer-index-remote",
                indexing.remote,
                |s, on| s.indexing.remote = on,
                cx,
            ),
            cx,
        ),
        form::row(
            "Skip home folders",
            "Do not count a home folder itself: it is usually huge. Its subfolders are still counted.",
            switch(
                "explorer-skip-home",
                indexing.skip_home,
                |s, on| s.indexing.skip_home = on,
                cx,
            ),
            cx,
        ),
        form::row(
            "Skip file system roots",
            "Do not count / or a drive's root.",
            switch(
                "explorer-skip-root",
                indexing.skip_root,
                |s, on| s.indexing.skip_root = on,
                cx,
            ),
            cx,
        ),
        form::stacked_row(
            "Folders never entered",
            "Counted, but not looked into, wherever they are. Separate names with commas.",
            view.input(Key::Excluded),
            view.error(Key::Excluded),
            cx,
        ),
        form::row(
            "Local entry limit",
            "Stop counting a local folder after this many entries.",
            div().w(rems(8.)).child(view.input(Key::MaxLocal)),
            cx,
        ),
        form::row(
            "Remote entry limit",
            "Stop counting a remote folder after this many entries; each folder costs a round trip.",
            div().w(rems(8.)).child(view.input(Key::MaxRemote)),
            cx,
        ),
    ];
    let limit_errors = [Key::MaxLocal, Key::MaxRemote]
        .into_iter()
        .filter_map(|key| view.error(key))
        .map(|error| form::error_text(error, cx))
        .collect::<Vec<_>>();
    v_flex()
        .w_full()
        .child(form::section("Folder statistics", statistics, cx))
        .children(limit_errors)
        .into_any_element()
}

fn render_open(
    view: &ExplorerPage,
    explorer: &ExplorerSettings,
    cx: &mut Context<ExplorerPage>,
) -> AnyElement {
    let remote_choices = REMOTE_EDITORS.map(|editor| (editor, editor));
    let open = vec![
        form::stacked_row(
            "On this computer",
            "Program and arguments for local files. Leave the program empty for the system's default application; a terminal editor needs a terminal, such as kitty -e nvim.",
            v_flex()
                .gap_2()
                .child(view.command(Key::Program(Side::Local), Key::Args(Side::Local)))
                .child(presets(
                    "explorer-local-preset",
                    &explorer.open.local.program,
                    &[("System default", "")],
                    Side::Local,
                    cx,
                )),
            view.error(Key::Args(Side::Local)),
            cx,
        ),
        form::stacked_row(
            "On servers",
            "The editor started in a new terminal tab on the server. {file} stands for the file; without it the file comes last.",
            v_flex()
                .gap_2()
                .child(view.command(Key::Program(Side::Remote), Key::Args(Side::Remote)))
                .child(presets(
                    "explorer-remote-preset",
                    &explorer.open.remote.program,
                    &remote_choices,
                    Side::Remote,
                    cx,
                )),
            view.error(Key::Args(Side::Remote)),
            cx,
        ),
    ];
    form::section("Open files", open, cx)
}

fn render_footer(view: &ExplorerPage, cx: &mut Context<ExplorerPage>) -> AnyElement {
    v_flex()
        .w_full()
        .when(view.rules == 0, |footer| footer
            .child(form::note(
                "Every file opens with the programs above. Add a file type to open some files differently.",
                cx,
            ))
            .child(div().border_t_1().border_color(cx.theme().border.opacity(0.5))))
        .child(
            h_flex()
                .py_2()
                .child(
                    Button::new("explorer-rule-add")
                        .small()
                        .icon(IconName::Plus)
                        .label("Add file type")
                        .on_click(cx.listener(|page, _, _, cx| {
                            page.settings
                                .update::<ExplorerSettings>(cx, |settings| {
                                    settings.open.rules.push(OpenRule::default());
                                })
                                .detach();
                        })),
                )
                .into_any_element()
        )
        .into_any_element()
}
