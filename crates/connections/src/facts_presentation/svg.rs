//! Connection images reuse GPUI asset loading and retire rasters with their sources.
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Asset, Context, DevicePixels, Entity, EntityId, Image,
    ImageCacheError, ImageFormat, ImageSource, RenderImage, SMOOTH_SVG_SCALE_FACTOR, SvgRenderer,
    SvgSize, Window, size,
};
use std::{cell::OnceCell, sync::Arc};

#[derive(Clone, Copy, Hash)]
pub(super) enum RasterSize {
    Intrinsic,
    FlagThumbnail,
}

pub(super) fn source(bytes: Vec<u8>, size: RasterSize) -> ImageSource {
    let image = Arc::new(Image::from_bytes(ImageFormat::Svg, bytes));
    let raster = OnceCell::<Entity<ScopedRaster>>::new();
    ImageSource::from(move |window: &mut Window, cx: &mut App| {
        let raster = raster.get_or_init(|| cx.new(|cx| ScopedRaster::new(image.clone(), size, cx)));
        let source = raster.read(cx).source.clone();
        let result = window.use_asset::<DecodeSvg>(&source, cx);
        if matches!(result, Some(Ok(_))) {
            let handle = window.window_handle();
            if !raster.read(cx).windows.contains(&handle) {
                let open = cx.windows();
                raster.update(cx, |raster, _| {
                    raster.windows.retain(|window| open.contains(window));
                    raster.windows.push(handle);
                });
            }
        }
        result
    })
}

struct ScopedRaster {
    source: (EntityId, Arc<Image>, RasterSize),
    windows: Vec<AnyWindowHandle>,
}

impl ScopedRaster {
    fn new(image: Arc<Image>, size: RasterSize, cx: &mut Context<Self>) -> Self {
        cx.on_release(Self::release).detach();
        Self {
            source: (cx.entity_id(), image, size),
            windows: Vec::new(),
        }
    }

    fn release(&mut self, cx: &mut App) {
        let result = cx.fetch_asset::<DecodeSvg>(&self.source);
        cx.remove_asset::<DecodeSvg>(&self.source);
        if let Some(Ok(image)) = result {
            cx.drop_image(image, None);
            for handle in self.windows.drain(..) {
                let _ = handle.update(cx, |_, window, _| window.refresh());
            }
        }
    }
}

enum DecodeSvg {}

impl Asset for DecodeSvg {
    type Source = (EntityId, Arc<Image>, RasterSize);
    type Output = Result<Arc<RenderImage>, ImageCacheError>;

    fn load(
        (_, image, size): Self::Source,
        cx: &mut App,
    ) -> impl Future<Output = Self::Output> + Send + 'static {
        let renderer = cx.svg_renderer();
        async move {
            match size {
                RasterSize::Intrinsic => image.to_image_data(renderer).map_err(Into::into),
                RasterSize::FlagThumbnail => flag_thumbnail(image.bytes(), &renderer),
            }
        }
    }
}

// The largest flag is 24 × 16 logical pixels in the editor. Keep detail for
// high-DPI windows without allocating the author's full canvas.
pub(super) fn flag_thumbnail(
    bytes: &[u8],
    renderer: &SvgRenderer,
) -> Result<Arc<RenderImage>, ImageCacheError> {
    const MAX_SIDE: f32 = 128.0;
    let parsed = renderer.parse_svg(bytes)?;
    let natural = parsed.intrinsic_size();
    let longest = natural.width.max(natural.height);
    let sizing = if longest * SMOOTH_SVG_SCALE_FACTOR <= MAX_SIDE {
        SvgSize::ScaleFactor(1.0)
    } else {
        let factor = MAX_SIDE / longest;
        let side =
            |length: f32| DevicePixels((length * factor).round().clamp(1.0, MAX_SIDE) as i32);
        SvgSize::ExactSize(size(side(natural.width), side(natural.height)))
    };
    renderer.render_parsed(&parsed, sizing).map_err(Into::into)
}
