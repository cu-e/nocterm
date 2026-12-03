//! Checked profile intents, independent of UI and persistence scheduling.
use nocterm_core::SharedError;

use nocterm_session::CredentialId;

use super::{Profile, ProfileId, Profiles};
use crate::credential_scope::CredentialScope;

const MAX_PROFILE_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, thiserror::Error)]
pub enum ProfileError {
    #[error(
        "This connection changed or was deleted in another view. Reopen the editor to load its current values; your draft was not saved."
    )]
    Conflict(ProfileId),
    #[error("Connection no longer exists")]
    MissingProfile(ProfileId),
    #[error("Group no longer exists")]
    MissingGroup(String),
    #[error("Group name cannot be empty")]
    EmptyGroup,
    #[error("Group changed; review it again.")]
    GroupChanged(String),
    #[error("Connection mutation exceeds the 64 KiB size limit.")]
    MutationSize,
    #[error("Connection fields exceed the 64 KiB size limit.")]
    ProfileSize,
    #[error("Could not encode connection fields: {0}")]
    Encoding(#[source] SharedError<toml::ser::Error>),
}

impl ProfileError {
    pub fn encoding(source: toml::ser::Error) -> Self {
        Self::Encoding(SharedError::from_error(source))
    }
}

#[derive(Clone)]
pub enum ProfileExpectation {
    Any,
    Absent,
    Snapshot(Box<Profile>),
}

#[derive(Clone)]
pub enum ProfileMutation {
    Save {
        profile: Box<Profile>,
        expected: ProfileExpectation,
    },
    Move {
        id: ProfileId,
        group: Option<String>,
        before: Option<ProfileId>,
    },
    Delete(ProfileId),
    RenameGroup {
        from: String,
        to: String,
    },
    Ungroup(String),
    DeleteGroup {
        group: String,
        expected: Vec<ProfileId>,
    },
    /// Moves the listed `members` of folder `from` to folder `to` (`None`: the top level).
    /// Connections of the folder that are not listed, such as one that joined it after it
    /// was shown, stay where they are.
    Regroup {
        members: Vec<ProfileId>,
        from: String,
        to: Option<String>,
    },
    /// Deletes the listed `members` of `group`, provided each is still in it.
    DeleteMembers {
        group: String,
        members: Vec<ProfileId>,
    },
    Credential {
        scope: CredentialScope,
        id: CredentialId,
    },
}

/// An owned profile that has passed the save size and encoding checks.
pub struct CheckedProfile(Profile);

impl CheckedProfile {
    pub fn new(profile: Profile) -> Result<Self, ProfileError> {
        validate_profile(&profile)?;
        Ok(Self(profile))
    }

    pub fn as_profile(&self) -> &Profile {
        &self.0
    }

    pub fn into_profile(self) -> Profile {
        self.0
    }
}

impl ProfileMutation {
    pub fn validate(&self) -> Result<(), ProfileError> {
        let metadata_bytes = match self {
            Self::Move { group, .. } => group.as_ref().map_or(0, String::len),
            Self::RenameGroup { from, to } => from.len().saturating_add(to.len()),
            Self::Regroup { from, to, .. } => from
                .len()
                .saturating_add(to.as_ref().map_or(0, String::len)),
            Self::Ungroup(group)
            | Self::DeleteGroup { group, .. }
            | Self::DeleteMembers { group, .. } => group.len(),
            Self::Credential { scope, .. } => scope
                .target()
                .host
                .len()
                .saturating_add(scope.target().user.len())
                .saturating_add(
                    serde_json::to_string(scope.auth())
                        .map_or(MAX_PROFILE_BYTES + 1, |text| text.len()),
                ),
            _ => 0,
        };
        if metadata_bytes > MAX_PROFILE_BYTES {
            return Err(ProfileError::MutationSize);
        }
        if let Self::Save { profile, .. } = self {
            validate_profile(profile)?;
        }
        Ok(())
    }

    pub fn apply(&self, profiles: &mut Profiles) -> Result<(), ProfileError> {
        match self {
            Self::Save { profile, expected } => {
                let current = profiles.get(profile.id);
                let matches = match expected {
                    ProfileExpectation::Any => true,
                    ProfileExpectation::Absent => current.is_none(),
                    ProfileExpectation::Snapshot(expected) => current == Some(expected.as_ref()),
                };
                if !matches {
                    return Err(ProfileError::Conflict(profile.id));
                }
                profiles.upsert(*profile.clone());
            }
            Self::Move { id, group, before } => {
                profiles.place(*id, group.clone(), *before)?;
            }
            Self::Delete(id) => {
                profiles.remove(*id);
            }
            Self::RenameGroup { from, to } => {
                require_group(profiles, from)?;
                let to = to.trim();
                if to.is_empty() {
                    return Err(ProfileError::EmptyGroup);
                }
                profiles.rename_group(from, to);
            }
            Self::Ungroup(group) => {
                require_group(profiles, group)?;
                profiles.ungroup(group);
            }
            Self::DeleteGroup { group, expected } => {
                require_group(profiles, group)?;
                let mut current: Vec<_> = profiles
                    .iter()
                    .filter(|profile| profile.group.as_deref() == Some(group))
                    .map(|profile| profile.id)
                    .collect();
                let mut expected = expected.clone();
                current.sort_by_cached_key(ToString::to_string);
                expected.sort_by_cached_key(ToString::to_string);
                if current != expected {
                    return Err(ProfileError::GroupChanged(group.clone()));
                }
                profiles.remove_group(group);
            }
            Self::Regroup { members, from, to } => {
                require_group(profiles, from)?;
                let to = match to.as_deref().map(str::trim) {
                    Some("") => return Err(ProfileError::EmptyGroup),
                    other => other,
                };
                profiles.regroup(members, from, to);
            }
            Self::DeleteMembers { group, members } => {
                require_group(profiles, group)?;
                let all_in = members.iter().all(|id| {
                    profiles
                        .get(*id)
                        .is_some_and(|profile| profile.group.as_deref() == Some(group))
                });
                if !all_in {
                    return Err(ProfileError::GroupChanged(group.clone()));
                }
                profiles.remove_members(group, members);
            }
            Self::Credential { scope, id } => {
                profiles.associate_credential(scope, *id);
            }
        }
        Ok(())
    }
}

fn validate_profile(profile: &Profile) -> Result<(), ProfileError> {
    let text = toml::to_string(profile).map_err(ProfileError::encoding)?;
    if text.len() > MAX_PROFILE_BYTES {
        return Err(ProfileError::ProfileSize);
    }
    Ok(())
}

fn require_group(profiles: &Profiles, group: &str) -> Result<(), ProfileError> {
    if profiles.has_group(group) {
        Ok(())
    } else {
        Err(ProfileError::MissingGroup(group.to_owned()))
    }
}
