//! Literal tool input, separate from the tool's result.
use gpui_kit::{
    App, ClipboardItem, HighlightStyle, IntoElement, RenderOnce, SharedString, StyledText,
    TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Rope, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        highlighter::{HighlightTheme, SyntaxHighlighter},
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use nocterm_ai::model::tools::ToolRecord;
use nocterm_ai::{
    TerminalCall, TransferFiles,
    tool_display::{self, ToolDisplay},
};
use nocterm_ui::IconName;
use serde_json::Value;
use std::{ops::Range, sync::Arc};

pub(in crate::panel) struct Source {
    pub label: &'static str,
    pub text: String,
    pub language: Option<&'static str>,
    pub parameters: Vec<String>,
    pub extra: Vec<Section>,
}

pub(in crate::panel) struct Section {
    pub label: &'static str,
    pub text: String,
    pub language: Option<&'static str>,
}

impl Source {
    fn plain(label: &'static str, text: String, language: Option<&'static str>) -> Self {
        Self {
            label,
            text,
            language,
            parameters: Vec::new(),
            extra: Vec::new(),
        }
    }

    pub(in crate::panel) fn redact(mut self) -> Self {
        let original = self.text.clone();
        self.text = nocterm_ai::redact::redact(&self.text);
        let mut changed = original != self.text;
        self.parameters = self
            .parameters
            .into_iter()
            .map(|text| nocterm_ai::redact::redact(&text))
            .collect();
        for section in &mut self.extra {
            let redacted = nocterm_ai::redact::redact(&section.text);
            changed |= redacted != section.text;
            section.text = redacted;
        }
        if changed && !self.parameters.iter().any(|text| text == "Secrets hidden") {
            self.parameters.push("Secrets hidden".into());
        }
        self
    }
}

fn requested_label(source: &mut Source) {
    source.label = match source.label {
        "Command" => "Requested command",
        "Input" => "Requested input",
        "Program" => "Requested program",
        "Terminal" => "Requested terminal",
        "Command handle" => "Requested command handle",
        "Connection" => "Requested connection",
        _ => "Requested scope",
    };
}

fn parameters_source(arguments: &Value) -> Source {
    Source::plain(
        "Requested parameters",
        super::tool_output::readable(arguments),
        None,
    )
}

pub(in crate::panel) fn source(call: &ToolRecord) -> Option<Source> {
    if let Some(display) = ToolDisplay::view(call) {
        let mut source = if let Some(request) = display.display_request() {
            let mut source = request_source(request);
            if matches!(
                display.outcome,
                Some(nocterm_ai::tool_display::ToolOutcome::Err(_))
            ) {
                requested_label(&mut source);
            }
            source
        } else {
            parameters_source(display.arguments.as_ref())
        };
        if display.redacted {
            source.parameters.push("Secrets hidden".into());
        }
        return Some(source);
    }
    if let Some(request) = tool_display::requested_call(call) {
        let mut source = request_source(request);
        requested_label(&mut source);
        return Some(source);
    }
    if let Some((_, arguments)) = tool_display::requested_arguments(call) {
        return Some(parameters_source(&arguments));
    }
    if let Some(input) = call.raw_input.as_ref().filter(|input| !input.is_null()) {
        let literal = ["command", "script", "code"]
            .into_iter()
            .find_map(|key| input.get(key).and_then(Value::as_str));
        return Some(match literal {
            Some(text) => Source::plain("Script", text.to_owned(), Some("bash")),
            None => Source::plain(
                "Tool input",
                input
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| serde_json::to_string_pretty(input).unwrap_or_default()),
                (!input.is_string()).then_some("json"),
            ),
        });
    }
    call.title
        .contains(['\n', '\r', '\u{2028}', '\u{2029}'])
        .then(|| Source::plain("Tool details", call.title.clone(), None))
}

#[expect(clippy::too_many_lines, reason = "predates the limit")]
fn request_source(call: TerminalCall) -> Source {
    match call {
        TerminalCall::RunCommand(v) => {
            let mut source = Source::plain("Command", v.command, Some("bash"));
            source.parameters = vec![
                format!("Timeout {} ms", v.timeout_ms.unwrap_or(30_000)),
                format!("Idle {} ms", v.idle_ms.unwrap_or(1000)),
            ];
            source
        }
        TerminalCall::SendInput(v) => {
            let mut source = Source::plain("Input", v.text, None);
            source.parameters.push(
                if v.press_enter {
                    "Enter after input"
                } else {
                    "No Enter"
                }
                .into(),
            );
            source
        }
        TerminalCall::ExecCommand(v) => {
            let script = shell_script(&v.program, &v.args);
            let mut source = if let Some(script) = script {
                let mut source = Source::plain("Command", script.to_owned(), Some("bash"));
                source.extra.push(Section {
                    label: "Program",
                    text: v.program,
                    language: None,
                });
                source
            } else {
                Source::plain("Program", v.program, None)
            };
            source.extra.push(Section {
                label: "Arguments",
                text: serde_json::to_string_pretty(&v.args).unwrap_or_default(),
                language: Some("json"),
            });
            if let Some(stdin) = v.stdin {
                source.extra.push(Section {
                    label: "Standard input",
                    text: stdin,
                    language: None,
                });
            }
            source.parameters = vec![
                format!("Timeout {} ms", v.timeout_ms.unwrap_or(30_000)),
                format!("Wait {} ms", v.yield_ms.unwrap_or(1000)),
            ];
            source
        }
        TerminalCall::ReadTerminal(v) => {
            let mut source = Source::plain("Terminal", v.terminal_id, None);
            source
                .parameters
                .push(format!("{} lines", v.lines.unwrap_or(200)));
            if let Some(cursor) = v.since {
                source.parameters.push(format!("Since line {cursor}"));
            }
            source
        }
        TerminalCall::ReadCommand(v) => {
            let mut source = Source::plain("Command handle", v.command_id, None);
            source.parameters = vec![
                format!("Terminal {}", v.terminal_id),
                format!("Wait {} ms", v.yield_ms.unwrap_or(0)),
            ];
            source
        }
        TerminalCall::CancelCommand(v) => {
            let mut source = Source::plain("Command handle", v.command_id, None);
            source
                .parameters
                .push(format!("Terminal {}", v.terminal_id));
            source
        }
        TerminalCall::OpenTerminal(v) => Source::plain("Connection", v.server_id, None),
        TerminalCall::ListTerminals => {
            Source::plain("Scope", "Terminals attached to this chat".into(), None)
        }
        TerminalCall::TransferFiles(v) => transfer_source(v),
        TerminalCall::ReadTransfer(v) => transfer_handle(v.transfer_id, v.yield_ms),
        TerminalCall::CancelTransfer(v) => transfer_handle(v.transfer_id, None),
        call @ (TerminalCall::ListFiles(_)
        | TerminalCall::ReadFile(_)
        | TerminalCall::WriteFile(_)
        | TerminalCall::EditFile(_)
        | TerminalCall::MakeDirectory(_)
        | TerminalCall::DeletePath(_)
        | TerminalCall::MovePath(_)) => file_source(call),
    }
}

/// A file call: its path, with what a change writes.
fn file_source(call: TerminalCall) -> Source {
    let terminal = call.terminal_id().unwrap_or_default().to_owned();
    let mut source = match call {
        TerminalCall::ListFiles(v) => Source::plain("Folder", v.path, None),
        TerminalCall::ReadFile(v) => {
            let mut source = Source::plain("File", v.path, None);
            source.parameters.push(format!(
                "From line {}, {} lines",
                v.start_line.unwrap_or(1),
                v.max_lines.unwrap_or(2000)
            ));
            source
        }
        TerminalCall::WriteFile(v) => {
            let mut source = Source::plain("Content", v.content, None);
            source.parameters.push(format!("File {}", v.path));
            if v.overwrite {
                source.parameters.push("Replaces an existing file".into());
            }
            source
        }
        TerminalCall::EditFile(v) => {
            let mut source = Source::plain("Replace", v.old_text, None);
            source.extra.push(Section {
                label: "With",
                text: v.new_text,
                language: None,
            });
            source.parameters.push(format!("File {}", v.path));
            if v.replace_all {
                source.parameters.push("Every occurrence".into());
            }
            source
        }
        TerminalCall::MakeDirectory(v) => Source::plain("New folder", v.path, None),
        TerminalCall::DeletePath(v) => Source::plain("Delete", v.path, None),
        TerminalCall::MovePath(v) => Source::plain("Move", format!("{}\n→ {}", v.from, v.to), None),
        _ => Source::plain("Tool input", String::new(), None),
    };
    source.parameters.push(format!("Terminal {terminal}"));
    source
}

fn transfer_source(v: TransferFiles) -> Source {
    let mut source = Source::plain("Sources", v.sources.join("\n"), None);
    source.parameters = vec![
        format!("From terminal {}", v.source_terminal_id),
        format!(
            "Into {} on terminal {}",
            v.destination, v.destination_terminal_id
        ),
        format!(
            "Existing files: {}",
            if v.overwrite { "replace" } else { "skip" }
        ),
    ];
    source
}

fn transfer_handle(transfer_id: String, wait_ms: Option<u64>) -> Source {
    let mut source = Source::plain("Transfer handle", transfer_id, None);
    if let Some(wait) = wait_ms {
        source.parameters.push(format!("Wait {wait} ms"));
    }
    source
}

fn shell_script<'a>(program: &str, args: &'a [String]) -> Option<&'a str> {
    let program = program.rsplit('/').next()?;
    if !matches!(program, "bash" | "sh") || !matches!(args.first()?.as_str(), "-c" | "-lc") {
        return None;
    }
    args.get(1).map(String::as_str)
}

pub(super) fn render(index: usize, source: Source, cx: &App) -> impl IntoElement {
    let mut container = v_flex()
        .id(("tool-input", index))
        .test_support()
        .w_full()
        .min_w_0()
        .max_w_full()
        .gap_1()
        .p_2()
        .rounded(px(6.))
        .bg(cx.theme().muted.opacity(0.5));
    container = container.child(section(
        index,
        None,
        source.label,
        source.text,
        source.language,
    ));
    if !source.parameters.is_empty() {
        container = container.child(
            h_flex()
                .flex_wrap()
                .gap_2()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .children(source.parameters),
        );
    }
    for (part, extra) in source.extra.into_iter().enumerate() {
        container = container.child(section(
            index,
            Some(part),
            extra.label,
            extra.text,
            extra.language,
        ));
    }
    container
}

fn section(
    index: usize,
    part: Option<usize>,
    label: &'static str,
    text: String,
    language: Option<&'static str>,
) -> impl IntoElement {
    let copy_label = match label {
        "Command" | "Requested command" => "Copy command",
        "Input" | "Requested input" => "Copy input",
        "Program" | "Requested program" => "Copy program",
        "Arguments" => "Copy arguments",
        "Standard input" => "Copy standard input",
        _ => "Copy tool input",
    };
    literal_section(
        index,
        part,
        "tool-input",
        Section {
            label,
            text,
            language,
        },
        copy_label,
        None,
    )
}

pub(super) fn literal_section(
    index: usize,
    part: Option<usize>,
    namespace: &'static str,
    section: Section,
    copy_label: &'static str,
    limit: Option<usize>,
) -> impl IntoElement {
    let key = |name: String| -> (SharedString, usize) {
        (
            part.map(|part| format!("{name}-extra-{part}"))
                .unwrap_or(name)
                .into(),
            index,
        )
    };
    let scroll_id = key(format!("{namespace}-scroll"));
    let code_id = key(format!("{namespace}-code"));
    let copy_id = key(format!("copy-{namespace}"));
    let Section {
        label,
        text,
        language,
    } = section;
    let mut end = limit.unwrap_or(text.len()).min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let truncated = end < text.len();
    let preview = SharedString::from(&text[..end]);
    v_flex()
        .w_full()
        .min_w_0()
        .gap_1()
        .child(
            h_flex()
                .justify_between()
                .gap_2()
                .text_xs()
                .child(label)
                .child(
                    Button::new(copy_id)
                        .ghost()
                        .xsmall()
                        .icon(IconName::Copy)
                        .label("Copy")
                        .accessibility_label(copy_label)
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                        }),
                ),
        )
        .child(super::literal_viewport::LiteralViewport::new(
            scroll_id,
            LiteralCode {
                id: code_id,
                text: preview,
                language,
            },
        ))
        .when(truncated, |section| {
            section.child("Preview limited to 200 KiB. Copy includes the full text.")
        })
}

#[derive(IntoElement)]
struct LiteralCode {
    id: (SharedString, usize),
    text: SharedString,
    language: Option<&'static str>,
}

struct LiteralHighlights {
    text: SharedString,
    language: &'static str,
    theme: Arc<HighlightTheme>,
    styles: Vec<(Range<usize>, HighlightStyle)>,
}

impl LiteralCode {
    fn highlights(&self, window: &mut Window, cx: &mut App) -> Vec<(Range<usize>, HighlightStyle)> {
        let Some(language) = self.language.filter(|_| self.text.len() <= 64 * 1024) else {
            return Vec::new();
        };
        let theme = cx.theme().highlight_theme.clone();
        // This belongs to the rendered section and expires with it.
        let cache = window.use_keyed_state(self.id.clone(), cx, |_, _| None::<LiteralHighlights>);
        cache.update(cx, |cached, _| {
            if let Some(hit) = cached.as_ref()
                && hit.language == language
                && hit.text == self.text
                && Arc::ptr_eq(&hit.theme, &theme)
            {
                return hit.styles.clone();
            }
            let mut highlighter = SyntaxHighlighter::new(language);
            highlighter.update(None, &Rope::from(self.text.as_ref()), None);
            let styles = highlighter.styles(&(0..self.text.len()), theme.as_ref());
            *cached = (styles.len() <= 4096).then(|| LiteralHighlights {
                text: self.text.clone(),
                language,
                theme,
                styles: styles.clone(),
            });
            styles
        })
    }
}

impl RenderOnce for LiteralCode {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let highlights = self.highlights(window, cx);
        div()
            .id(self.id)
            .test_support()
            .flex_shrink_0()
            .font_family(cx.theme().mono_font_family.clone())
            .text_color(cx.theme().foreground)
            .text_xs()
            .whitespace_nowrap()
            .child(StyledText::new(self.text).with_highlights(highlights))
    }
}
