// Nocterm modifications, licensed under the upstream Apache-2.0 license.
use super::*;

impl CosmicTextSystem {
    /// Returns the selected face's weight and style, which may differ from the request.
    pub fn font_weight_and_style(
        &self,
        font_id: FontId,
    ) -> Result<(gpui::FontWeight, gpui::FontStyle)> {
        let state = self.0.read();
        let font = state
            .loaded_fonts
            .get(font_id.0)
            .context("invalid font ID")?;
        let face = state
            .font_system
            .db()
            .face(font.font.id())
            .context("font face not found")?;
        let style = match face.style {
            cosmic_text::Style::Normal => gpui::FontStyle::Normal,
            cosmic_text::Style::Italic => gpui::FontStyle::Italic,
            cosmic_text::Style::Oblique => gpui::FontStyle::Oblique,
        };
        Ok((gpui::FontWeight(face.weight.0 as f32), style))
    }

    /// Builds reports for unresolved source indices after an outer text system
    /// has applied its own fallback.
    pub fn missing_glyphs(
        &self,
        text: &str,
        font_runs: &[FontRun],
        missing_text_indices: impl IntoIterator<Item = usize>,
    ) -> Vec<MissingGlyph> {
        self.0
            .read()
            .missing_glyphs(text, font_runs, missing_text_indices)
    }

    pub fn new(system_font_fallback: &str) -> Self {
        let mut font_system = FontSystem::new();
        exclude_unsupported_emoji(font_system.db_mut());

        Self(RwLock::new(CosmicTextSystemState {
            font_system,
            scratch: ShapeBuffer::default(),
            swash_scale_context: ScaleContext::new(),
            pending_glyph_images: HashMap::default(),
            loaded_fonts: Vec::new(),
            loaded_font_ids_by_key: HashMap::default(),
            font_ids_by_family_cache: HashMap::default(),
            system_font_fallback: system_font_fallback.to_string(),
            missing_glyph_sink: None,
        }))
    }

    pub fn new_without_system_fonts(system_font_fallback: &str) -> Self {
        let font_system = FontSystem::new_with_locale_and_db(
            "en-US".to_string(),
            cosmic_text::fontdb::Database::new(),
        );

        Self(RwLock::new(CosmicTextSystemState {
            font_system,
            scratch: ShapeBuffer::default(),
            swash_scale_context: ScaleContext::new(),
            pending_glyph_images: HashMap::default(),
            loaded_fonts: Vec::new(),
            loaded_font_ids_by_key: HashMap::default(),
            font_ids_by_family_cache: HashMap::default(),
            system_font_fallback: system_font_fallback.to_string(),
            missing_glyph_sink: None,
        }))
    }
}

// Swash reads the COLRv0 base glyph records, but not the COLRv1 paint graph.
// Noto's COLRv1-only build advertises coverage with empty outline glyphs.
// Exclude it before shaping so a bitmap face of the same family can be used.
fn exclude_unsupported_emoji(db: &mut cosmic_text::fontdb::Database) {
    let unsupported: SmallVec<[_; 1]> = db
        .faces()
        .filter(|face| check_is_known_emoji_font(&face.post_script_name))
        .map(|face| face.id)
        .filter(|&id| db.with_face_data(id, colrv1_only).unwrap_or(false))
        .collect();
    for id in unsupported {
        db.remove_face(id);
    }
}

fn colrv1_only(bytes: &[u8], index: u32) -> bool {
    use swash::{FontRef, TableProvider as _, tag_from_bytes};

    let Some(font) = FontRef::from_index(bytes, index as usize) else {
        return false;
    };
    // Big-endian u16 version and u16 count of legacy base glyph records.
    font.table_by_tag(tag_from_bytes(b"COLR"))
        .is_some_and(|table| table.starts_with(&[0, 1, 0, 0]))
        && font.table_by_tag(tag_from_bytes(b"CBDT")).is_none()
}
