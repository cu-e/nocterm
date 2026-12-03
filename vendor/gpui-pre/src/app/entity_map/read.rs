// Nocterm modifications, licensed under the upstream Apache-2.0 license.
use super::{Entity, EntityId, EntityMap, double_lease_panic};
use crate::App;
use std::any::{Any, type_name};

impl EntityMap {
    #[inline(always)]
    pub fn read<T: 'static>(&self, entity: &Entity<T>) -> &T {
        self.read_with_tracking::<T, true>(entity)
    }

    #[inline(always)]
    fn read_with_tracking<T: 'static, const TRACK: bool>(&self, entity: &Entity<T>) -> &T {
        self.assert_valid_context(entity);
        self.read_inner::<TRACK>(entity.entity_id)
            .and_then(|entity| entity.downcast_ref())
            .unwrap_or_else(|| double_lease_panic("read", type_name::<T>()))
    }

    #[inline(never)]
    fn read_inner<const TRACK: bool>(&self, id: EntityId) -> Option<&dyn Any> {
        if TRACK {
            self.accessed_entities.borrow_mut().insert(id);
        }
        self.entities.get(id).map(Box::as_ref)
    }
}

impl<T: 'static> Entity<T> {
    /// Grab a reference to this entity from the context.
    #[inline]
    pub fn read<'a>(&self, cx: &'a App) -> &'a T {
        cx.entities.read(self)
    }

    /// Nocterm: read without registering a render dependency or a current window.
    ///
    /// Use for projections that explicitly observe changes and invalidate the relevant view.
    #[inline]
    pub fn read_untracked<'a>(&self, cx: &'a App) -> &'a T {
        cx.entities.read_with_tracking::<T, false>(self)
    }
}
