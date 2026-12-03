//! The table's rows: every binding in effect, then every command without
//! one, and the search over them.
use gpui_kit::{App, SharedString};
use nocterm_keymap::{Binding, KeymapHandle, Source, humanize, normalize, offered};

/// One line of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub action: String,
    pub label: SharedString,
    pub description: SharedString,
    /// `None` for a command with no binding.
    pub keystrokes: Option<String>,
    pub context: Option<String>,
    pub source: Option<Source>,
    /// Whether the user changed this command's bindings.
    pub customized: bool,
}

/// The context a new binding of `action` goes in: where its defaults are,
/// else where its feature's view is.
pub(crate) fn default_context(action: &str, defaults: &[Binding]) -> Option<String> {
    if let Some(binding) = defaults.iter().find(|binding| binding.action == action) {
        return binding.context.clone();
    }
    Some(
        match action.split_once("::").map(|(namespace, _)| namespace) {
            Some("terminal") => "Terminal",
            Some("agent") => "AgentPanel",
            _ => "Workspace",
        }
        .to_owned(),
    )
}

pub(crate) fn rows(keymap: &KeymapHandle, cx: &App) -> Vec<Row> {
    let docs = cx.action_documentation();
    let customized = keymap.customized_actions(cx);
    let row = |action: &str, binding: Option<&Binding>| Row {
        action: action.to_owned(),
        label: humanize(action).into(),
        description: docs
            .get(action)
            .map(|doc| doc.trim().trim_end_matches('.').to_owned())
            .unwrap_or_default()
            .into(),
        keystrokes: binding.map(|binding| binding.keystrokes.clone()),
        context: binding.and_then(|binding| binding.context.clone()),
        source: binding.map(|binding| binding.source),
        customized: customized.contains(action),
    };
    let bindings = keymap.bindings(cx);
    let bound: std::collections::BTreeSet<_> = bindings
        .iter()
        .map(|binding| binding.action.as_str())
        .collect();
    let mut rows: Vec<Row> = bindings
        .iter()
        .filter(|binding| offered(&binding.action))
        .map(|binding| row(&binding.action, Some(binding)))
        .collect();
    let mut unbound: Vec<&str> = cx
        .all_action_names()
        .iter()
        .copied()
        .filter(|name| offered(name))
        // A command that cannot be built without arguments is sent by a menu; a binding to it
        // would be skipped when the keymap loads.
        .filter(|name| cx.build_action(name, None).is_ok())
        .filter(|name| !bound.contains(name))
        .collect();
    unbound.sort_unstable();
    unbound.dedup();
    rows.extend(unbound.into_iter().map(|action| row(action, None)));
    rows.sort_by(|a, b| a.label.cmp(&b.label).then(a.keystrokes.cmp(&b.keystrokes)));
    rows
}

/// Search data prepared once per authoritative binding revision.
pub(crate) struct SearchTerms {
    text: String,
    keys: Option<String>,
}

impl SearchTerms {
    pub(crate) fn new(row: &Row) -> Self {
        let text = format!(
            "{} {} {} {} {}",
            row.label,
            row.action,
            row.description,
            row.keystrokes.as_deref().unwrap_or("unbound"),
            row.context.as_deref().unwrap_or_default(),
        )
        .to_lowercase();
        let keys = row
            .keystrokes
            .as_deref()
            .and_then(|keys| normalize(keys).ok())
            .map(|keys| keys.to_lowercase());
        Self { text, keys }
    }
}

/// All query words must appear somewhere in the row. A normalized shortcut
/// also matches regardless of the order of its modifiers.
pub(crate) struct Query {
    text: String,
    keys: Option<String>,
}
impl Query {
    pub(crate) fn new(query: &str) -> Self {
        let text = query.trim().to_lowercase();
        let keys = text
            .contains('-')
            .then(|| normalize(&text).ok())
            .flatten()
            .map(|keys| keys.to_lowercase());
        Self { text, keys }
    }
    pub(crate) fn matches(&self, row: &SearchTerms) -> bool {
        self.keys
            .as_ref()
            .is_some_and(|keys| row.keys.as_ref() == Some(keys))
            || self
                .text
                .split_whitespace()
                .all(|word| row.text.contains(word))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn matches(row: &Row, query: &str) -> bool {
        Query::new(query).matches(&SearchTerms::new(row))
    }

    fn row(keys: Option<&str>) -> Row {
        Row {
            action: "workspace::ToggleSidebar".into(),
            label: "Workspace: Toggle Sidebar".into(),
            description: "Show or hide the sidebar".into(),
            keystrokes: keys.map(str::to_owned),
            context: Some("Workspace".into()),
            source: Some(Source::Default),
            customized: false,
        }
    }

    #[test]
    fn search_matches_words_anywhere_and_shortcuts_in_any_order() {
        let bound = row(Some("ctrl-shift-e"));
        assert!(matches(&bound, "toggle"));
        assert!(matches(&bound, "SIDEBAR hide"));
        assert!(matches(&bound, "shift-ctrl-e"));
        assert!(matches(&bound, "ctrl-shift"));
        assert!(!matches(&bound, "toggle terminal"));
        assert!(matches(&row(None), "unbound"));
    }

    #[test]
    fn new_bindings_go_where_the_feature_lives() {
        assert_eq!(
            default_context("terminal::Copy", &[]).as_deref(),
            Some("Terminal")
        );
        assert_eq!(
            default_context("vault::Thing", &[]).as_deref(),
            Some("Workspace")
        );
    }
}
