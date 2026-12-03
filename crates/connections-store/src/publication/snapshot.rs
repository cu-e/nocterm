use super::*;
use nocterm_connections_model::profiles::{CheckedProfile, Profile, ProfileError};
use std::collections::{HashMap, HashSet};
#[derive(Clone, PartialEq)]
pub(crate) struct ProfileSnapshot {
    profiles: Profiles,
    generation: u64,
    effects: Vec<StampedEffect>,
    epochs: nocterm_connections_model::profile_authority::ObservationEpochs,
}
#[derive(Clone, PartialEq)]
struct StampedEffect {
    generation: u64,
    effect: Effect,
}
#[derive(Clone, PartialEq)]
enum Effect {
    Unlink(Vec<ProfileId>),
    /// Removed profiles that reached their host through jump hosts.
    Forget(Vec<ProfileId>),
    Credential {
        scope: CredentialScope,
        id: CredentialId,
    },
}

impl ProfileSnapshot {
    pub(crate) fn new(profiles: Profiles) -> Self {
        let epochs =
            nocterm_connections_model::profile_authority::ObservationEpochs::imported(&profiles);
        Self {
            profiles,
            generation: 0,
            effects: Vec::new(),
            epochs,
        }
    }
    pub(crate) fn apply(
        &mut self,
        mutation: &ProfileMutation,
        consumed: u64,
        load_error: Option<&Arc<ConnectionStorageError>>,
    ) -> Result<(), ConnectionsError> {
        let mut candidate = self.profiles.clone();
        mutation.apply(&mut candidate)?;
        let effects = match mutation {
            ProfileMutation::Credential { scope, id } => vec![Effect::Credential {
                scope: scope.clone(),
                id: *id,
            }],
            ProfileMutation::Delete(_)
            | ProfileMutation::DeleteGroup { .. }
            | ProfileMutation::DeleteMembers { .. } => {
                let survivors: HashSet<_> = candidate.iter().map(|profile| profile.id).collect();
                removal_effects(
                    self.profiles
                        .iter()
                        .filter(|profile| !survivors.contains(&profile.id)),
                )
            }
            ProfileMutation::Save { .. }
            | ProfileMutation::Move { .. }
            | ProfileMutation::RenameGroup { .. }
            | ProfileMutation::Ungroup(_)
            | ProfileMutation::Regroup { .. } => Vec::new(),
        };
        if candidate == self.profiles && effects.is_empty() {
            return Ok(());
        }
        if let Some(error) = load_error {
            return Err(ConnectionsError::read_only(error.clone()));
        }
        self.commit(candidate, effects, consumed)
    }

    pub(crate) fn apply_creates<'a>(
        &mut self,
        profiles: impl Iterator<Item = &'a CheckedProfile>,
        consumed: u64,
    ) -> Result<Vec<Result<(), ProfileError>>, ConnectionsError> {
        let mut candidate = self.profiles.clone();
        let outcomes: Vec<_> = profiles
            .map(|profile| candidate.insert_missing(profile))
            .collect();
        if outcomes.iter().any(Result::is_ok) {
            self.commit(candidate, Vec::new(), consumed)?;
        }
        Ok(outcomes)
    }

    pub(crate) fn clear_profiles(
        &mut self,
        consumed: u64,
        load_error: Option<&Arc<ConnectionStorageError>>,
    ) -> Result<(), ConnectionsError> {
        if let Some(error) = load_error {
            return Err(ConnectionsError::read_only(error.clone()));
        }
        if self.profiles.is_empty() {
            return Ok(());
        }
        // Legacy documents can contain several rows with one ID. A recent
        // changes only when the last row with that ID is removed.
        let last_positions: HashMap<_, _> = self
            .profiles
            .iter()
            .enumerate()
            .map(|(position, profile)| (profile.id, position))
            .collect();
        let remaining = self.profiles.without_profiles();
        let effects = removal_effects(
            self.profiles
                .iter()
                .enumerate()
                .filter(|(position, profile)| last_positions[&profile.id] == *position)
                .map(|(_, profile)| profile),
        );
        self.commit(remaining, effects, consumed)
    }

    fn commit(
        &mut self,
        candidate: Profiles,
        effects: Vec<Effect>,
        consumed: u64,
    ) -> Result<(), ConnectionsError> {
        let generation = self
            .generation
            .checked_add(1)
            .ok_or(ConnectionsError::RevisionExhausted)?;
        self.epochs
            .transition(&self.profiles, &candidate, generation);
        self.profiles = candidate;
        self.generation = generation;
        self.effects.retain(|effect| effect.generation > consumed);
        for effect in effects {
            self.effects.push(StampedEffect {
                generation: self.generation,
                effect,
            });
        }
        Ok(())
    }
    pub(crate) fn profiles(&self) -> &Profiles {
        &self.profiles
    }
    pub(crate) fn into_profiles(self) -> Profiles {
        self.profiles
    }
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }
    pub(crate) fn has_effects_since(&self, consumed: u64) -> bool {
        self.effects
            .iter()
            .any(|effect| effect.generation > consumed)
    }
    pub(crate) fn publication(
        &self,
    ) -> nocterm_connections_model::profile_authority::ProfilePublication {
        self.epochs.publication(self.generation, &self.profiles)
    }
    pub(crate) fn apply_effects(&self, recents: &mut Recents, consumed: u64) {
        for effect in self
            .effects
            .iter()
            .filter(|effect| effect.generation > consumed)
        {
            match &effect.effect {
                Effect::Unlink(ids) => {
                    for id in ids {
                        recents.unlink(*id);
                    }
                }
                Effect::Forget(ids) => {
                    for id in ids {
                        recents.forget(*id);
                    }
                }
                Effect::Credential { scope, id } => {
                    recents.associate_credential(scope, *id, &self.profiles);
                }
            }
        }
    }
}

fn removal_effects<'a>(profiles: impl Iterator<Item = &'a Profile>) -> Vec<Effect> {
    let mut direct = Vec::new();
    let mut routed = Vec::new();
    for profile in profiles {
        if profile.jump_hosts.is_empty() {
            direct.push(profile.id);
        } else {
            routed.push(profile.id);
        }
    }
    [
        (!direct.is_empty()).then_some(Effect::Unlink(direct)),
        (!routed.is_empty()).then_some(Effect::Forget(routed)),
    ]
    .into_iter()
    .flatten()
    .collect()
}
