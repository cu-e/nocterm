//! Pure saved-profile format and checked collection transitions.
mod mutation;
pub use crate::recents::{MAX_RECENTS, Recent, Recents};
pub use mutation::{CheckedProfile, ProfileError, ProfileExpectation, ProfileMutation};
use std::{
    collections::{HashMap, HashSet},
    fmt,
    sync::Arc,
};

use crate::{credential_scope::CredentialScope, jump_route::JumpHostEntry};
use nocterm_session::{Auth, CredentialId, ShellLaunch, Target};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Identifies a saved connection across renames and edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProfileId(Uuid);

impl ProfileId {
    /// Identifier bytes are supplied by an adapter or deterministic caller.
    pub fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(Uuid::from_bytes(bytes))
    }
}

impl fmt::Display for ProfileId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// A saved connection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// Existing AI-shared description; retain its persisted field name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Human notes, never projected into agent context.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    #[serde(
        default,
        skip_serializing_if = "nocterm_session::SessionOptions::is_default"
    )]
    pub options: nocterm_session::SessionOptions,
    pub id: ProfileId,
    /// Shown in the sidebar and on the tab.
    pub name: String,
    #[serde(flatten)]
    pub target: Target,
    #[serde(default, skip_serializing_if = "is_auto")]
    pub auth: Auth,
    /// The sidebar folder it is filed under; none keeps it at the top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential: Option<CredentialId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch: Option<ShellLaunch>,
    /// The sidebar icon, as an operating system id from the presentation catalogue; none
    /// shows the system detected on connecting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// The icon's colour as `#RRGGBB`; none uses the system's brand colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_color: Option<String>,
    /// The flag shown, as a lower-case ISO 3166-1 alpha-2 code; none shows
    /// the detected country.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    /// Hosts to jump through, in order, before reaching this one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub jump_hosts: Vec<JumpHostEntry>,
}

fn is_auto(auth: &Auth) -> bool {
    *auth == Auth::Auto
}

/// The contents of `connections.toml`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Profiles {
    /// Forward-compatible tables belong to the document, even when not interpreted.
    #[serde(flatten)]
    extra: std::collections::BTreeMap<String, toml::Value>,
    /// Remember folders even after their last connection is moved or deleted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    folders: Vec<String>,
    // Committed and candidate documents share unchanged rows.
    #[serde(default, rename = "connection")]
    list: Vec<Arc<Profile>>,
}

impl Profiles {
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Profile> {
        self.list.iter().map(Arc::as_ref)
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn associate_credential(&mut self, scope: &CredentialScope, id: CredentialId) {
        for profile in &mut self.list {
            if scope.admits_profile(profile) && profile.credential != Some(id) {
                Arc::make_mut(profile).credential = Some(id);
            }
        }
    }

    pub fn get(&self, id: ProfileId) -> Option<&Profile> {
        self.iter().find(|profile| profile.id == id)
    }

    /// Resolve a saved-profile association in its canonical display spelling.
    pub fn get_by_canonical_id(&self, text: &str) -> Option<&Profile> {
        let id: ProfileId = text.parse().ok()?;
        let mut buffer = Uuid::encode_buffer();
        if id.0.as_hyphenated().encode_lower(&mut buffer) != text {
            return None;
        }
        self.get(id)
    }

    /// Adds a size-checked profile only while its ID is absent.
    pub fn insert_missing(&mut self, profile: &CheckedProfile) -> Result<(), ProfileError> {
        let profile = profile.as_profile();
        if self.get(profile.id).is_some() {
            return Err(ProfileError::Conflict(profile.id));
        }
        self.remember_group(profile.group.as_deref());
        self.list.push(Arc::new(profile.clone()));
        Ok(())
    }

    /// Replaces the profile with the same id, or adds it at the end.
    pub fn upsert(&mut self, profile: Profile) {
        let previous = self.get(profile.id).and_then(|item| item.group.clone());
        self.remember_group(previous.as_deref());
        self.remember_group(profile.group.as_deref());
        match self
            .list
            .iter_mut()
            .find(|existing| existing.id == profile.id)
        {
            Some(existing) => *existing = Arc::new(profile),
            None => self.list.push(Arc::new(profile)),
        }
    }

    /// Files the profile under `group` and places it just before `before`,
    /// or at the end when `before` is absent, the profile itself or gone.
    /// The list order is the order the sidebar shows.
    pub fn place(
        &mut self,
        id: ProfileId,
        group: Option<String>,
        before: Option<ProfileId>,
    ) -> Result<(), ProfileError> {
        let ix = self
            .list
            .iter()
            .position(|profile| profile.id == id)
            .ok_or(ProfileError::MissingProfile(id))?;
        if before == Some(id) {
            // Dropped on its own row: it stays where it is.
            self.remember_group(self.list[ix].group.clone().as_deref());
            self.remember_group(group.as_deref());
            if self.list[ix].group != group {
                Arc::make_mut(&mut self.list[ix]).group = group;
            }
            return Ok(());
        }
        let mut profile = self.list.remove(ix);
        self.remember_group(profile.group.as_deref());
        self.remember_group(group.as_deref());
        if profile.group != group {
            Arc::make_mut(&mut profile).group = group;
        }
        let at = before
            .filter(|before| *before != id)
            .and_then(|before| self.list.iter().position(|p| p.id == before))
            .unwrap_or(self.list.len());
        self.list.insert(at, profile);
        Ok(())
    }

    pub fn remove(&mut self, id: ProfileId) -> Option<Profile> {
        let ix = self.list.iter().position(|profile| profile.id == id)?;
        let profile = self.list.remove(ix);
        self.remember_group(profile.group.as_deref());
        Some(Arc::unwrap_or_clone(profile))
    }

    /// An empty document retaining its folders and fields from other versions.
    pub fn without_profiles(&self) -> Self {
        let mut known: HashSet<&str> = self.folders.iter().map(String::as_str).collect();
        let mut folders = self.folders.clone();
        folders.extend(self.list.iter().filter_map(|profile| {
            let group = profile.group.as_deref()?;
            known.insert(group).then(|| group.to_owned())
        }));
        if folders.len() != self.folders.len() {
            folders.sort();
        }
        Self {
            extra: self.extra.clone(),
            folders,
            list: Vec::new(),
        }
    }

    /// Whether `name` is an existing or remembered folder.
    pub fn has_group(&self, name: &str) -> bool {
        self.folders.iter().any(|folder| folder == name)
            || self
                .list
                .iter()
                .any(|profile| profile.group.as_deref() == Some(name))
    }

    /// Renames a folder; renaming onto an existing folder merges the two.
    pub fn rename_group(&mut self, from: &str, to: &str) {
        if from == to {
            return;
        }
        for profile in &mut self.list {
            if profile.group.as_deref() == Some(from) {
                Arc::make_mut(profile).group = Some(to.to_owned());
            }
        }
        self.forget_group(from);
        self.remember_group(Some(to));
    }

    /// Files the folder's connections at the top level and forgets the folder.
    pub fn ungroup(&mut self, group: &str) {
        for profile in &mut self.list {
            if profile.group.as_deref() == Some(group) {
                Arc::make_mut(profile).group = None;
            }
        }
        self.forget_group(group);
    }

    /// Moves the `members` that are in folder `from` to folder `to` (`None`: the top
    /// level); connections of the folder that are not listed keep it.
    pub fn regroup(&mut self, members: &[ProfileId], from: &str, to: Option<&str>) {
        if to == Some(from) {
            return;
        }
        for profile in &mut self.list {
            if profile.group.as_deref() == Some(from) && members.contains(&profile.id) {
                Arc::make_mut(profile).group = to.map(str::to_owned);
            }
        }
        self.forget_group(from);
        self.remember_group(to);
    }

    /// Deletes the `members` that are in `group`, returning the removed ones.
    pub fn remove_members(&mut self, group: &str, members: &[ProfileId]) -> Vec<Profile> {
        let (removed, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.list)
            .into_iter()
            .partition(|profile| {
                profile.group.as_deref() == Some(group) && members.contains(&profile.id)
            });
        self.list = kept;
        self.forget_group(group);
        removed.into_iter().map(Arc::unwrap_or_clone).collect()
    }

    /// Deletes the folder and its connections, returning the removed ones.
    pub fn remove_group(&mut self, group: &str) -> Vec<Profile> {
        let (removed, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.list)
            .into_iter()
            .partition(|profile| profile.group.as_deref() == Some(group));
        self.list = kept;
        self.forget_group(group);
        removed.into_iter().map(Arc::unwrap_or_clone).collect()
    }

    fn forget_group(&mut self, group: &str) {
        self.folders.retain(|existing| existing != group);
    }

    fn remember_group(&mut self, group: Option<&str>) {
        if let Some(group) = group
            && !self.folders.iter().any(|existing| existing == group)
        {
            self.folders.push(group.to_owned());
            self.folders.sort();
        }
    }

    /// Existing and remembered folders, sorted case-insensitively.
    pub fn groups(&self) -> Vec<&str> {
        let names: HashSet<&str> = self
            .folders
            .iter()
            .map(String::as_str)
            .chain(
                self.list
                    .iter()
                    .filter_map(|profile| profile.group.as_deref()),
            )
            .collect();
        let mut groups: Vec<_> = names.into_iter().collect();
        groups.sort_by_cached_key(|name| (name.to_lowercase(), *name));
        groups
    }

    /// Group and filter once, rather than rescanning every profile for every
    /// folder. Members keep the user's order, which drag and drop changes.
    pub fn grouped(&self, filter: &str) -> (Vec<&Profile>, Vec<(String, Vec<&Profile>)>) {
        let mut filter = ProfileFilter::new(filter);
        let mut groups: HashMap<&str, Vec<&Profile>> = HashMap::new();
        if filter.query.is_empty() {
            groups.extend(self.folders.iter().map(|name| (name.as_str(), Vec::new())));
        }
        let mut top = Vec::new();
        for profile in self.iter() {
            if !filter.matches(profile) {
                continue;
            }
            if let Some(group) = profile.group.as_deref() {
                groups.entry(group).or_default().push(profile);
            } else {
                top.push(profile);
            }
        }
        let mut groups: Vec<_> = groups.into_iter().collect();
        groups.sort_by_cached_key(|(name, _)| (name.to_lowercase(), *name));
        let groups = groups
            .into_iter()
            .map(|(name, members)| (name.to_owned(), members))
            .collect();
        (top, groups)
    }

    /// The only profile matching the filter, when there is exactly one.
    pub fn single_match(&self, filter: &str) -> Option<&Profile> {
        let mut filter = ProfileFilter::new(filter);
        let mut matches = self.iter().filter(|profile| filter.matches(profile));
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    /// The profiles filed under `group` (`None`: at the top level) that match
    /// `filter`, in the user's order.
    pub fn in_group<'a>(&'a self, group: Option<&str>, filter: &str) -> Vec<&'a Profile> {
        let mut filter = ProfileFilter::new(filter);
        self.iter()
            .filter(|profile| profile.group.as_deref() == group && filter.matches(profile))
            .collect()
    }
}

impl Profile {
    /// Whether `filter` occurs, ignoring case, in the name, the destination or
    /// the folder. An empty filter matches everything.
    pub fn matches(&self, filter: &str) -> bool {
        ProfileFilter::new(filter).matches(self)
    }
}

struct ProfileFilter {
    query: String,
    folded: String,
}
impl ProfileFilter {
    fn new(query: &str) -> Self {
        Self {
            query: query.trim().to_lowercase(),
            folded: String::new(),
        }
    }

    fn matches(&mut self, profile: &Profile) -> bool {
        self.query.is_empty()
            || [
                profile.name.as_str(),
                profile.description.as_str(),
                profile.target.host.as_str(),
                profile.target.user.as_str(),
                profile.group.as_deref().unwrap_or_default(),
            ]
            .into_iter()
            .any(|field| self.contains(field))
    }

    fn contains(&mut self, field: &str) -> bool {
        if !field.is_ascii() {
            return field.to_lowercase().contains(&self.query);
        }
        if field.len() < self.query.len() {
            return false;
        }
        self.folded.clear();
        self.folded.push_str(field);
        self.folded.make_ascii_lowercase();
        self.folded.contains(&self.query)
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ProfileIdParseError(#[from] uuid::Error);
impl std::str::FromStr for ProfileId {
    type Err = ProfileIdParseError;
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Ok(Self(text.parse()?))
    }
}
#[cfg(test)]
mod tests;
