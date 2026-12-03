// SPDX-License-Identifier: Apache-2.0

use std::{
    any::TypeId,
    borrow::Borrow,
    hash::{Hash, Hasher},
};

use collections::FxHashMap;

use crate::{ElementId, GlobalElementId};

/// The path and type of an element state held across consecutive frames.
#[derive(Clone, Eq, PartialEq)]
pub(super) struct ElementStateKey(pub GlobalElementId, pub TypeId);

impl ElementStateKey {
    pub(super) fn take_from<V>(
        path: &[ElementId],
        state_type: TypeId,
        next: &mut FxHashMap<Self, V>,
        rendered: &mut FxHashMap<Self, V>,
    ) -> (Self, Option<V>) {
        let lookup: ElementStateKeyRef<'_> = (path, state_type);
        let query = &lookup as &dyn ElementStateIdentity;
        if let Some((key, state)) = next
            .remove_entry(query)
            .or_else(|| rendered.remove_entry(query))
        {
            (key, Some(state))
        } else {
            let id = GlobalElementId(path.into());
            (Self(id, state_type), None)
        }
    }
}

/// A frame can look up the state directly from the window's element ID stack.
type ElementStateKeyRef<'a> = (&'a [ElementId], TypeId);

trait ElementStateIdentity {
    fn identity(&self) -> ElementStateKeyRef<'_>;
}

impl ElementStateIdentity for ElementStateKey {
    fn identity(&self) -> ElementStateKeyRef<'_> {
        (self.0.as_ref(), self.1)
    }
}

impl ElementStateIdentity for ElementStateKeyRef<'_> {
    fn identity(&self) -> ElementStateKeyRef<'_> {
        *self
    }
}

impl Hash for ElementStateKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.identity().hash(state);
    }
}

impl Hash for dyn ElementStateIdentity + '_ {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.identity().hash(state);
    }
}

impl PartialEq for dyn ElementStateIdentity + '_ {
    fn eq(&self, other: &Self) -> bool {
        self.identity() == other.identity()
    }
}

impl Eq for dyn ElementStateIdentity + '_ {}

impl<'a> Borrow<dyn ElementStateIdentity + 'a> for ElementStateKey {
    fn borrow(&self) -> &(dyn ElementStateIdentity + 'a) {
        self
    }
}
