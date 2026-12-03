//! Images and embedded fallbacks are shared presentation, never raw fact acquisition.
use gpui_kit::ImageSource;
use nocterm_connections_model::observation::{CountryCode, FlagBytes};
use nocterm_connections_store::FlagState;
use std::{cell::RefCell, collections::HashMap};
mod svg;
#[derive(Default)]
pub(crate) struct FactsPresentation {
    images: RefCell<HashMap<CountryCode, FlagImage>>,
    icons: RefCell<HashMap<(&'static str, u32), ImageSource>>,
}
impl FactsPresentation {
    pub(crate) fn flag(&self, code: CountryCode, state: Option<FlagState>) -> Option<ImageSource> {
        let mut images = self.images.borrow_mut();
        let source = match state {
            Some(FlagState::Ready(bytes)) => Some(bytes),
            Some(FlagState::Unavailable) => None,
            // A new attempt must not reuse its previous result or fallback.
            None | Some(FlagState::Requested | FlagState::Loading) => {
                images.remove(&code);
                return None;
            }
        };
        if let Some(cached) = images.get(&code)
            && cached.same_source(source.as_ref())
        {
            return cached.image.clone();
        }
        let bytes = source.as_ref().map_or_else(
            || crate::geo::builtin_flag(code.as_str()),
            |bytes| Some(bytes.bytes().to_vec()),
        );
        let byte_cost = bytes.as_ref().map_or(0, Vec::len)
            + source.as_ref().map_or(0, |bytes| bytes.bytes().len());
        // Installation-scoped, at most 64 entries and 4 MiB of retained SVG bytes.
        // Clearing the small cache on saturation also evicts obsolete country choices.
        images.remove(&code);
        if images.len() >= 64
            || images.values().map(|image| image.byte_cost).sum::<usize>() + byte_cost
                > 4 * 1024 * 1024
        {
            images.clear();
        }
        let image = bytes.map(|bytes| svg::source(bytes, svg::RasterSize::FlagThumbnail));
        images.insert(
            code,
            FlagImage {
                source,
                image: image.clone(),
                byte_cost,
            },
        );
        image
    }
    pub(crate) fn icon_for(&self, os: &crate::os::Os, color: Option<&str>) -> Option<ImageSource> {
        let (color, rgb) = color
            .and_then(|color| crate::os::rgb(color).map(|rgb| (color, rgb)))
            .or_else(|| crate::os::rgb(os.color).map(|rgb| (os.color, rgb)))?;
        let mut icons = self.icons.borrow_mut();
        let key = (os.id, rgb);
        if let Some(image) = icons.get(&key) {
            return Some(image.clone());
        }
        // OS catalog identity and validated RGB are the complete rendering inputs.
        if icons.len() >= 256 {
            icons.clear();
        }
        let image = svg::source(crate::os::svg(os, color), svg::RasterSize::Intrinsic);
        icons.insert(key, image.clone());
        Some(image)
    }
}
struct FlagImage {
    // Retaining the source makes pointer equality safe even after raw-cache eviction.
    source: Option<FlagBytes>,
    image: Option<ImageSource>,
    byte_cost: usize,
}
impl FlagImage {
    fn same_source(&self, source: Option<&FlagBytes>) -> bool {
        match (self.source.as_ref(), source) {
            (Some(old), Some(new)) => std::ptr::eq(old.bytes(), new.bytes()),
            (None, None) => true,
            _ => false,
        }
    }
}
#[cfg(test)]
mod tests;
