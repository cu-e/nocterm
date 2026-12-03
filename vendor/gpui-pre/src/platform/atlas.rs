// Nocterm modifications, licensed under the upstream Apache-2.0 license.
use super::{AtlasKey, AtlasTile};
use crate::{DevicePixels, Result, Size};
use std::borrow::Cow;

/// Platform storage for sprites referenced by a window's scene.
pub trait PlatformAtlas {
    /// The builder runs with the atlas locked and must not re-enter the same atlas.
    fn get_or_insert_with<'a>(
        &self,
        key: AtlasKey,
        build: &mut dyn FnMut() -> Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>,
    ) -> Result<Option<AtlasTile>>;

    /// Removes the tile associated with `key`.
    fn remove(&self, key: &AtlasKey);

    /// An unavailable graphics device cannot build a new scene. The window can
    /// still drive its platform's recovery with a present request.
    fn device_lost(&self) -> bool {
        false
    }

    /// Reports whether a test tile is currently resident.
    #[cfg(any(test, feature = "test-support", feature = "bench-support"))]
    fn contains(&self, _key: &AtlasKey) -> bool {
        false
    }
}
