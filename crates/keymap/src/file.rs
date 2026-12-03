//! The keymap file format, shared by the defaults and the user's file, and
//! how the two combine.
use std::{collections::BTreeMap, env};

use crate::KeymapError;
use gpui_kit::Keystroke;
use serde::{Deserialize, Serialize};

/// The action that unbinds keystrokes in a user keymap.
pub const UNBOUND: &str = "none";

/// Sections of bindings, each in one key context.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct KeymapFile {
    #[serde(default, rename = "section", skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<Section>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Section {
    /// The key context predicate; none binds everywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    /// The platforms the section applies to; empty means all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub os: Vec<String>,
    /// Keystrokes to action names.
    #[serde(default)]
    pub bindings: BTreeMap<String, String>,
}

impl Section {
    pub fn applies_here(&self) -> bool {
        self.os.is_empty() || self.os.iter().any(|os| os == env::consts::OS)
    }
}

/// Where a binding comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Default,
    User,
}

/// One keystroke sequence bound to an action in a context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub context: Option<String>,
    pub keystrokes: String,
    pub action: String,
    pub source: Source,
}

/// `keystrokes` written the one way the keymap writes them: `ctrl-shift-p`,
/// sequences separated by single spaces.
pub fn normalize(keystrokes: &str) -> Result<String, KeymapError> {
    let parts = keystrokes
        .split_whitespace()
        .enumerate()
        .map(|(index, part)| {
            Keystroke::parse(part)
                .map(|keystroke| keystroke.unparse())
                .map_err(|source| KeymapError::InvalidStroke { index, source })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if parts.is_empty() {
        return Err(KeymapError::EmptySequence);
    }
    Ok(parts.join(" "))
}

fn canonical_keys(keystrokes: &str) -> String {
    normalize(keystrokes).unwrap_or_else(|_| keystrokes.to_owned())
}

impl KeymapFile {
    /// The bindings for this platform, in file order.
    pub(crate) fn here(&self) -> impl Iterator<Item = (&Option<String>, &String, &String)> {
        self.sections
            .iter()
            .filter(|section| section.applies_here())
            .flat_map(|section| {
                section
                    .bindings
                    .iter()
                    .map(move |(keys, action)| (&section.context, keys, action))
            })
    }

    /// The action `keystrokes` runs in `context`, if this file binds it.
    pub fn action_for(&self, context: &Option<String>, keystrokes: &str) -> Option<&str> {
        let wanted = canonical_keys(keystrokes);
        self.here()
            .filter(|(c, k, _)| *c == context && canonical_keys(k) == wanted)
            .last()
            .map(|(_, _, action)| action.as_str())
    }

    fn bindings_mut(&mut self, context: &Option<String>) -> &mut BTreeMap<String, String> {
        let ix = match self
            .sections
            .iter()
            .position(|section| section.context == *context && section.os.is_empty())
        {
            Some(ix) => ix,
            None => {
                self.sections.push(Section {
                    context: context.clone(),
                    ..Section::default()
                });
                self.sections.len() - 1
            }
        };
        &mut self.sections[ix].bindings
    }

    /// Binds `keystrokes` to `action` in `context`, replacing what it ran.
    pub fn set(&mut self, context: &Option<String>, keystrokes: &str, action: &str) {
        self.remove(context, keystrokes);
        let keystrokes = canonical_keys(keystrokes);
        self.bindings_mut(context)
            .insert(keystrokes, action.to_owned());
    }

    /// Forgets what this file says about `keystrokes` in `context`.
    pub fn remove(&mut self, context: &Option<String>, keystrokes: &str) {
        let wanted = canonical_keys(keystrokes);
        for section in &mut self.sections {
            if section.context == *context {
                section
                    .bindings
                    .retain(|keys, _| canonical_keys(keys) != wanted);
            }
        }
        self.sections.retain(|section| !section.bindings.is_empty());
    }

    /// Forgets every entry `keep` rejects.
    pub fn retain(&mut self, mut keep: impl FnMut(&Option<String>, &str, &str) -> bool) {
        for section in &mut self.sections {
            let context = section.context.clone();
            section
                .bindings
                .retain(|keys, action| keep(&context, keys, action));
        }
        self.sections.retain(|section| !section.bindings.is_empty());
    }
}

/// The bindings in effect: the defaults, with the user's entries replacing
/// or removing the ones with the same keystrokes and context.
pub fn merge(defaults: &KeymapFile, user: &KeymapFile) -> Vec<Binding> {
    let mut bindings = Vec::new();
    let mut positions: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    let entries = defaults
        .here()
        .map(|entry| (entry, Source::Default))
        .chain(user.here().map(|entry| (entry, Source::User)));
    for ((context, keys, action), source) in entries {
        let wanted = (context.as_deref(), canonical_keys(keys));
        if let Some(replaced) = positions.remove(&wanted) {
            for position in replaced {
                bindings[position] = None;
            }
        }
        if action != UNBOUND {
            // GPUI can serialize a key override into a spelling whose next
            // normalization changes it. Compare against the published spelling,
            // as if we had read it back from each previous binding.
            positions
                .entry((wanted.0, canonical_keys(&wanted.1)))
                .or_default()
                .push(bindings.len());
            bindings.push(Some(Binding {
                context: context.clone(),
                keystrokes: wanted.1,
                action: action.clone(),
                source,
            }));
        }
    }
    bindings.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(text: &str) -> KeymapFile {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn user_entries_replace_and_remove_defaults() {
        let defaults = file(
            r#"
[[section]]
context = "Workspace"
[section.bindings]
"ctrl-e" = "workspace::SwapSides"
"ctrl-j" = "workspace::ToggleLocalTerminal"
"#,
        );
        let user = file(
            r#"
[[section]]
context = "Workspace"
[section.bindings]
"ctrl-e" = "none"
"alt-e" = "workspace::SwapSides"
"#,
        );
        let merged = merge(&defaults, &user);
        let find = |keys: &str| merged.iter().find(|b| b.keystrokes == keys);
        assert!(find("ctrl-e").is_none());
        assert_eq!(find("alt-e").unwrap().source, Source::User);
        assert_eq!(find("ctrl-j").unwrap().source, Source::Default);
    }

    #[test]
    fn unbinding_a_normalized_override_removes_all_matches_in_its_context() {
        let defaults = file(
            r#"
[[section]]
[section.bindings]
"A->global" = "global"
[[section]]
context = "Workspace"
[section.bindings]
"A->x" = "first"
"A->y" = "second"
"ctrl-j" = "keep"
"ctrl-k" = "old"
"invalid-key" = "legacy"
[[section]]
os = ["unavailable-test-platform"]
context = "Workspace"
[section.bindings]
"ctrl-q" = "unavailable"
"#,
        );
        let mut user = file(
            r#"
[[section]]
context = "Workspace"
[section.bindings]
"ctrl-k" = "new"
"invalid-key" = "none"
"#,
        );
        let actions = |user: &KeymapFile| {
            merge(&defaults, user)
                .into_iter()
                .map(|binding| binding.action)
                .collect::<Vec<_>>()
        };
        assert_eq!(actions(&user), ["global", "first", "second", "keep", "new"]);
        user.set(&Some("Workspace".into()), "shift-a", UNBOUND);
        assert_eq!(actions(&user), ["global", "keep", "new"]);
    }

    #[test]
    #[ignore = "manual performance measurement"]
    fn measure_large_keymap_merge() {
        use std::{hint::black_box, io::Write as _, time::Instant};

        let section = |start, end| Section {
            context: Some("Workspace".into()),
            bindings: (start..end)
                .map(|index| (format!("ctrl-alt-f11 k{index} z"), format!("Action{index}")))
                .collect(),
            ..Section::default()
        };
        for size in [64, 260, 1024] {
            let defaults = KeymapFile {
                sections: vec![section(0, size / 3)],
            };
            let user = KeymapFile {
                sections: vec![section(size / 6, size)],
            };
            let mut durations = [std::time::Duration::ZERO; 11];
            for duration in &mut durations {
                let start = Instant::now();
                let bindings = black_box(merge(black_box(&defaults), black_box(&user)));
                *duration = start.elapsed();
                assert_eq!(bindings.len(), size);
                assert_eq!(bindings.first().unwrap().action, "Action0");
                assert_eq!(bindings[size / 6 - 1].source, Source::Default);
                assert_eq!(bindings[size / 6].source, Source::User);
            }
            durations.sort_unstable();
            writeln!(
                std::io::stdout().lock(),
                "{size} bindings, median {:?}",
                durations[durations.len() / 2]
            )
            .unwrap();
        }
    }

    #[test]
    fn keystrokes_are_compared_as_written_by_the_keymap() {
        assert_eq!(
            normalize("shift-ctrl-P").unwrap(),
            normalize("ctrl-shift-P").unwrap()
        );
        let mut user = KeymapFile::default();
        let context = Some("Workspace".to_owned());
        user.set(&context, "shift-ctrl-k", "a::B");
        user.set(&context, "ctrl-shift-k", "a::C");
        assert_eq!(user.sections[0].bindings.len(), 1);
        assert_eq!(user.action_for(&context, "ctrl-shift-k"), Some("a::C"));
        user.remove(&context, "ctrl-shift-k");
        assert!(user.sections.is_empty());
    }

    #[test]
    fn invalid_shortcuts_keep_the_native_parse_cause_and_chord_position() {
        assert!(matches!(
            normalize(" \n\t "),
            Err(KeymapError::EmptySequence)
        ));
        let error = normalize("ctrl-k invalid-key").unwrap_err();
        let KeymapError::InvalidStroke { index, source } = &error else {
            panic!("expected native keystroke failure")
        };
        assert_eq!(*index, 1);
        assert_eq!(source.keystroke, "invalid-key");
        assert!(
            std::error::Error::source(&error)
                .unwrap()
                .is::<gpui_kit::InvalidKeystrokeError>()
        );
        assert!(
            error
                .to_string()
                .starts_with("invalid-key: Invalid keystroke")
        );
    }

    #[test]
    fn invalid_legacy_keystrokes_still_use_the_raw_key_for_lookup_and_removal() {
        let mut user = KeymapFile::default();
        user.set(&None, "invalid-key", "a::B");
        assert_eq!(user.action_for(&None, "invalid-key"), Some("a::B"));
        user.remove(&None, "invalid-key");
        assert!(user.action_for(&None, "invalid-key").is_none());
    }
}
