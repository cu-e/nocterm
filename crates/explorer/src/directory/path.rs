//! Pure path resolution and bounded completion state. No filesystem or UI work.
use super::CompletionKind;
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Directory {
    Local(PathBuf),
    Remote(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    pub directory: Directory,
    pub head: String,
    pub prefix: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub name: String,
    pub directory: bool,
}

#[derive(Clone, Debug, thiserror::Error)]
pub enum PathError {
    #[error("Enter a directory path.")]
    EmptyOrInvalid,
    #[error("The home directory is unavailable.")]
    HomeUnavailable,
}

pub fn resolve(
    value: &str,
    base: &Directory,
    home: Option<&Directory>,
) -> Result<Directory, PathError> {
    if value.is_empty() || value.contains('\0') {
        return Err(PathError::EmptyOrInvalid);
    }
    if value == "~" {
        return home.cloned().ok_or(PathError::HomeUnavailable);
    }
    if let Some(relative) = value.strip_prefix("~/").or_else(|| {
        matches!(base, Directory::Local(_))
            .then(|| value.strip_prefix("~\\"))
            .flatten()
            .filter(|_| cfg!(windows))
    }) {
        return home
            .map(|home| join(home, relative))
            .ok_or(PathError::HomeUnavailable);
    }
    Ok(join(base, value))
}

fn join(base: &Directory, value: &str) -> Directory {
    match base {
        Directory::Local(base) => Directory::Local(base.join(value)),
        Directory::Remote(base) => Directory::Remote(if value.starts_with('/') {
            value.into()
        } else {
            nocterm_session::fs::path::join(base, value)
        }),
    }
}

pub fn query(value: &str, base: &Directory, home: Option<&Directory>) -> Result<Query, PathError> {
    let value = if value == "~" { "~/" } else { value };
    let separator = value
        .rfind(|c| c == '/' || (c == '\\' && cfg!(windows) && matches!(base, Directory::Local(_))));
    let (head, prefix) = match separator {
        Some(index) => (&value[..index + 1], &value[index + 1..]),
        None => ("", value),
    };
    Ok(Query {
        directory: if head.is_empty() {
            base.clone()
        } else {
            resolve(head, base, home)?
        },
        head: head.into(),
        prefix: prefix.into(),
    })
}

#[derive(Default)]
pub struct Cycle {
    entries: Arc<[Candidate]>,
    matches: Vec<usize>,
    selected: Option<usize>,
    head: String,
}
impl Cycle {
    pub fn candidate_count(&self) -> usize {
        self.matches.len()
    }
    pub fn candidate(&self, index: usize) -> Option<&Candidate> {
        self.entries.get(*self.matches.get(index)?)
    }
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn new(query: Query, entries: &[Candidate]) -> Self {
        Self::matching(query, entries.into(), CompletionKind::Directories)
    }
    /// Editing a prefix reuses the names in the caller's bounded directory snapshot.
    pub fn matching(query: Query, entries: Arc<[Candidate]>, kind: CompletionKind) -> Self {
        let matches = entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                (kind == CompletionKind::Paths || entry.directory)
                    && entry.name.starts_with(&query.prefix)
            })
            .map(|(index, _)| index)
            .collect();
        Self {
            entries,
            matches,
            head: query.head,
            selected: None,
        }
    }
    pub fn step(&mut self, reverse: bool) -> Option<String> {
        let count = self.matches.len();
        if count == 0 {
            return None;
        }
        let index = match (self.selected, reverse) {
            (None, false) => 0,
            (None, true) => count - 1,
            (Some(index), false) => (index + 1) % count,
            (Some(index), true) => (index + count - 1) % count,
        };
        self.choose(index)
    }
    pub fn choose(&mut self, index: usize) -> Option<String> {
        let entry = self.entries.get(*self.matches.get(index)?)?;
        self.selected = Some(index);
        Some(format!(
            "{}{}{}",
            self.head,
            entry.name,
            if entry.directory { "/" } else { "" }
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn base() -> Directory {
        Directory::Remote("/work/current".into())
    }
    #[test]
    fn relative_absolute_home_and_spaces_remain_literal() {
        let home = Directory::Remote("/home/資料".into());
        assert_eq!(
            resolve("../a b/", &base(), None).unwrap(),
            Directory::Remote("/work/current/../a b/".into())
        );
        assert_eq!(
            resolve("/root/", &base(), None).unwrap(),
            Directory::Remote("/root/".into())
        );
        assert_eq!(
            resolve("~/a", &base(), Some(&home)).unwrap(),
            Directory::Remote("/home/資料/a".into())
        );
        assert_eq!(resolve("~", &base(), Some(&home)).unwrap(), home);
        assert!(resolve("~/a", &base(), None).is_err());
        assert!(resolve("", &base(), None).is_err());
        assert!(resolve("a\0b", &base(), None).is_err());
    }
    #[test]
    fn query_handles_root_empty_relative_and_home() {
        for (input, directory, head, prefix) in [
            ("/", "/", "/", ""),
            ("/etc/ss", "/etc/", "/etc/", "ss"),
            ("", "/work/current", "", ""),
            ("../.hid", "/work/current/../", "../", ".hid"),
            ("~/資料", "/home/test/", "~/", "資料"),
        ] {
            assert_eq!(
                query(
                    input,
                    &base(),
                    Some(&Directory::Remote("/home/test".into()))
                )
                .unwrap(),
                Query {
                    directory: Directory::Remote(directory.into()),
                    head: head.into(),
                    prefix: prefix.into()
                }
            );
        }
    }
    #[test]
    fn candidates_exclude_files_and_cycle_directories_both_ways_without_narrowing() {
        let entries = vec![
            Candidate {
                name: "abc".into(),
                directory: true,
            },
            Candidate {
                name: "abd".into(),
                directory: true,
            },
            Candidate {
                name: "ab-file".into(),
                directory: false,
            },
        ];
        let mut cycle = Cycle::new(query("ab", &base(), None).unwrap(), &entries);
        assert_eq!(cycle.candidate_count(), 2);
        assert_eq!(cycle.step(false).as_deref(), Some("abc/"));
        assert_eq!(cycle.step(false).as_deref(), Some("abd/"));
        assert_eq!(cycle.step(false).as_deref(), Some("abc/"));
        assert_eq!(cycle.step(true).as_deref(), Some("abd/"));
        let mut reverse = Cycle::new(query("ab", &base(), None).unwrap(), &entries);
        assert_eq!(reverse.step(true).as_deref(), Some("abd/"));
        let mut paths = Cycle::matching(
            query("~/ab", &base(), Some(&base())).unwrap(),
            Arc::from(entries.as_slice()),
            CompletionKind::Paths,
        );
        assert_eq!(paths.step(true).as_deref(), Some("~/ab-file"));
        assert_eq!(paths.step(false).as_deref(), Some("~/abc/"));
        assert!(
            Cycle::new(query("z", &base(), None).unwrap(), &entries)
                .step(false)
                .is_none()
        );
    }
    #[test]
    fn local_resolution_does_not_normalize_away_symlink_parent_traversal() {
        let base = Directory::Local(PathBuf::from("/tmp/current"));
        assert_eq!(
            resolve("link/../data", &base, None).unwrap(),
            Directory::Local(PathBuf::from("/tmp/current/link/../data"))
        );
    }
}
