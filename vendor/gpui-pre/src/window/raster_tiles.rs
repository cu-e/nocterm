// Nocterm: share one glyph raster/atlas lookup across uses in a window draw.
use std::{borrow::Cow, hash::BuildHasher};

use collections::FxBuildHasher;

use crate::geometry::IsZero;
use crate::{AtlasTile, DevicePixels, PlatformAtlas, Point, RenderGlyphParams, Result, TextSystem};

const SLOTS: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RasterTile {
    pub(super) offset: Point<DevicePixels>,
    pub(super) tile: AtlasTile,
}

struct Entry {
    generation: u64,
    params: RenderGlyphParams,
    raster: Option<RasterTile>,
}

/// A bounded, direct-mapped cache for one window draw.
///
/// Entries are valid only in the draw that obtained them from the atlas.
/// An atlas clear or font/scale change before the next draw can therefore
/// never turn a stale entry into a hit. A collision replaces the cache entry
/// without affecting the atlas itself.
#[derive(Default)]
pub(super) struct RasterTiles {
    entries: Box<[Option<Entry>]>,
}

impl RasterTiles {
    pub(super) fn resolve(
        &mut self,
        generation: u64,
        params: RenderGlyphParams,
        text: &TextSystem,
        atlas: &dyn PlatformAtlas,
    ) -> Result<Option<RasterTile>> {
        self.lookup(generation, params, |params| {
            let bounds = text.raster_bounds(params)?;
            if bounds.is_zero() {
                return Ok(None);
            }
            let tile = atlas
                .get_or_insert_with(params.clone().into(), &mut || {
                    let (size, bytes) = text.rasterize_glyph(params, bounds)?;
                    Ok(Some((size, Cow::Owned(bytes))))
                })?
                .expect("glyph rasterization returns pixels or an error");
            Ok(Some(RasterTile {
                offset: bounds.origin,
                tile,
            }))
        })
    }

    fn lookup(
        &mut self,
        generation: u64,
        params: RenderGlyphParams,
        load: impl FnOnce(&RenderGlyphParams) -> Result<Option<RasterTile>>,
    ) -> Result<Option<RasterTile>> {
        if self.entries.is_empty() {
            self.entries = std::iter::repeat_with(|| None).take(SLOTS).collect();
        }
        let index = FxBuildHasher.hash_one(&params) as usize & (SLOTS - 1);
        let slot = &mut self.entries[index];
        if let Some(entry) = slot.as_ref()
            && entry.generation == generation
            && entry.params == params
        {
            return Ok(entry.raster);
        }
        let raster = load(&params)?;
        *slot = Some(Entry {
            generation,
            params,
            raster,
        });
        Ok(raster)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AtlasTextureId, AtlasTextureKind, Bounds, FontId, GlyphId, TileId, point, px};

    fn glyph() -> RenderGlyphParams {
        RenderGlyphParams {
            font_id: FontId(1),
            glyph_id: GlyphId(1),
            font_size: px(15.),
            subpixel_variant: point(0, 0),
            scale_factor: 1.,
            is_emoji: false,
            subpixel_rendering: true,
            dilation: 0,
        }
    }

    #[test]
    fn repeated_glyphs_load_once_per_draw_even_for_empty_rasters() {
        let mut tiles = RasterTiles::default();
        let mut lookups = 0;
        for generation in 1..=3 {
            for _ in 0..20_000 {
                assert_eq!(
                    tiles
                        .lookup(generation, glyph(), |_| {
                            lookups += 1;
                            Ok(None)
                        })
                        .unwrap(),
                    None
                );
            }
            assert_eq!(lookups, generation);
        }
    }

    #[test]
    fn differing_subpixel_positions_and_failed_loads_cannot_reuse_a_tile() {
        let mut tiles = RasterTiles::default();
        tiles.lookup(1, glyph(), |_| Ok(None)).unwrap();
        let mut different = glyph();
        different.subpixel_variant.x = 1;
        assert!(
            tiles
                .lookup(1, different.clone(), |_| anyhow::bail!("atlas unavailable"))
                .is_err()
        );
        let mut retried = false;
        tiles
            .lookup(1, different, |_| {
                retried = true;
                Ok(None)
            })
            .unwrap();
        assert!(retried);
    }

    #[test]
    fn a_new_draw_resolves_the_atlas_tile_and_keeps_its_raster_offset() {
        let mut tiles = RasterTiles::default();
        let raster = RasterTile {
            offset: point(DevicePixels(-3), DevicePixels(7)),
            tile: AtlasTile {
                texture_id: AtlasTextureId {
                    index: 0,
                    kind: AtlasTextureKind::Subpixel,
                },
                tile_id: TileId(1),
                padding: 0,
                bounds: Bounds::default(),
            },
        };
        tiles.lookup(1, glyph(), |_| Ok(Some(raster))).unwrap();
        assert_eq!(
            tiles.lookup(1, glyph(), |_| unreachable!()).unwrap(),
            Some(raster)
        );
        let mut replacement = raster;
        replacement.tile.tile_id = TileId(2);
        assert_eq!(
            tiles.lookup(2, glyph(), |_| Ok(Some(replacement))).unwrap(),
            Some(replacement)
        );
    }
}
