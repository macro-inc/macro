//! Rendering: slide display lists and rasterization.

pub mod build;
pub mod chart;
mod chart_user_shapes;
pub mod image;
pub mod label;
pub mod metafile;
pub mod paint;
pub mod raster;
pub mod scene;
pub mod table;
pub mod text;

use crate::error::Result;
use crate::font::FontDb;
use crate::model::fill::BlipEffect;
use crate::model::presentation::{PartRef, Presentation};
use crate::units::EMU_PER_PT;
pub use build::Layer;
use build::{Builder, PartLoader};
use image::cache::ImageKey;
use paint::ImageSource;
use scene::{Node, Raster};
use std::sync::Arc;

/// Gives the slide builder access to parts and decoded pictures.
pub struct RenderLoader<'a> {
    /// The presentation being rendered.
    pub pres: &'a mut Presentation,
    /// Fonts (metafile text).
    pub fonts: &'a FontDb,
    /// Output pixels per point, when drawing a raster of known size.
    pub pixels_per_point: Option<f32>,
}

impl ImageSource for RenderLoader<'_> {
    fn pixels_per_point(&self) -> Option<f32> {
        self.pixels_per_point
    }

    fn size(&mut self, part: &str) -> Option<(u32, u32)> {
        if let Some(size) = self.pres.images.size(part) {
            return Some(size);
        }
        self.raster(part).map(|r| (r.width, r.height))
    }

    fn raster(&mut self, part: &str) -> Option<Arc<Raster>> {
        let key = ImageKey::decoded(part);
        if let Some(r) = self.pres.images.get(&key) {
            return r;
        }
        let decoded =
            self.pres
                .read_bytes(part)
                .ok()
                .and_then(|bytes| match image::sniff(&bytes) {
                    image::Format::Emf | image::Format::Wmf => metafile::parse(&bytes, self.fonts)
                        .ok()
                        .map(|m| Arc::new(metafile_raster(&m))),
                    _ => image::decode_raster(&bytes).ok().map(Arc::new),
                });
        self.pres.images.insert(key, decoded.clone());
        decoded
    }

    fn fitted(
        &mut self,
        part: &str,
        effects: &[BlipEffect],
        crop: [f32; 4],
        within: [f32; 4],
        size: (u32, u32),
    ) -> Option<Arc<Raster>> {
        let key = ImageKey {
            part: part.to_owned(),
            variant: format!("fit {size:?} {crop:?} {within:?} {effects:?}"),
        };
        if let Some(r) = self.pres.images.get(&key) {
            return r;
        }
        let base = self.raster(part)?;
        let small = image::fit(&base, crop, within, size.0, size.1);
        let fitted = Arc::new(image::prepare(&small, effects, true, 0));
        self.pres.images.insert(key, Some(fitted.clone()));
        Some(fitted)
    }

    fn prepared(
        &mut self,
        part: &str,
        effects: &[BlipEffect],
        bordered: bool,
        halvings: u32,
    ) -> Option<Arc<Raster>> {
        if effects.is_empty() && !bordered && halvings == 0 {
            return self.raster(part);
        }
        let key = ImageKey {
            part: part.to_owned(),
            variant: format!("{bordered} /{halvings} {effects:?}"),
        };
        if let Some(r) = self.pres.images.get(&key) {
            return r;
        }
        let base = self.raster(part)?;
        let prepared = Arc::new(image::prepare(&base, effects, bordered, halvings));
        self.pres.images.insert(key, Some(prepared.clone()));
        Some(prepared)
    }
}

impl PartLoader for RenderLoader<'_> {
    fn part(&mut self, name: &str) -> Option<PartRef> {
        self.pres.part(name).ok()
    }

    fn metafile(&mut self, part: &str) -> Option<Arc<metafile::Metafile>> {
        if let Some(m) = self.pres.metafiles.get(part) {
            return m.clone();
        }
        let parsed = self
            .pres
            .read_bytes(part)
            .ok()
            .and_then(|bytes| match image::sniff(&bytes) {
                image::Format::Emf | image::Format::Wmf => {
                    metafile::parse(&bytes, self.fonts).ok().map(Arc::new)
                }
                _ => None,
            });
        self.pres.metafiles.insert(part.to_owned(), parsed.clone());
        parsed
    }

    fn laid_out_diagram(
        &mut self,
        ctx: &crate::model::presentation::SlideContext,
        shape: u32,
        data_part: &str,
    ) -> Option<PartRef> {
        let doc =
            crate::edit::smartart::drawing_for_render(self.pres, ctx, shape, data_part, self.fonts)
                .ok()??;
        let name = format!("{}#laid-out-diagram-{shape}", ctx.slide.name);
        Some(PartRef {
            rels: Arc::new(crate::opc::Relationships::empty(&name)),
            name,
            doc: Arc::new(doc),
        })
    }
}

/// Rasterizes a metafile at about 150 DPI (capped at 2048 pixels per side).
/// The longest side, in pixels, of a rendered slide.
const MAX_RASTER_SIDE: u32 = 16_384;
/// The most pixels a slide render allocates (128 MiB of RGBA).
const MAX_RASTER_PIXELS: u32 = 1 << 25;

fn metafile_raster(m: &metafile::Metafile) -> Raster {
    let scale = (150.0 / 72.0f32).min(2048.0 / m.width_pt.max(m.height_pt).max(1.0));
    let w = ((m.width_pt * scale).ceil() as u32).max(1);
    let h = ((m.height_pt * scale).ceil() as u32).max(1);
    raster::rasterize(&m.nodes, w, h, scale)
}

impl Presentation {
    /// The display list of slide `index` (scene units are points). Here and
    /// below, `index` may instead be the id of a slide master or layout
    /// (see [`crate::model::masters`]), which draws it as Slide Master view does.
    pub fn slide_display_list(&mut self, index: usize, fonts: &FontDb) -> Result<Vec<Node>> {
        self.layer_display_list(index, Layer::All, fonts)
    }

    /// The display list of one layer of slide `index`.
    pub fn layer_display_list(
        &mut self,
        index: usize,
        layer: Layer,
        fonts: &FontDb,
    ) -> Result<Vec<Node>> {
        self.display_list_at(index, layer, fonts, None)
    }

    /// [`Self::layer_display_list`] for a raster of `pixels_per_point`.
    fn display_list_at(
        &mut self,
        index: usize,
        layer: Layer,
        fonts: &FontDb,
        pixels_per_point: Option<f32>,
    ) -> Result<Vec<Node>> {
        let document_fonts = self.document_font_db(fonts);
        let fonts = document_fonts.as_deref().unwrap_or(fonts);
        let ctx = self.page_context(index)?;
        let mut loader = RenderLoader {
            pres: self,
            fonts,
            pixels_per_point,
        };
        let mut b = Builder {
            fonts,
            loader: &mut loader,
        };
        Ok(b.slide_layer(&ctx, layer))
    }

    /// Renders slide `index` at `width_px` pixels wide (height follows the slide aspect).
    pub fn render_slide(&mut self, index: usize, width_px: u32, fonts: &FontDb) -> Result<Raster> {
        self.render_layer(index, Layer::All, width_px, fonts)
    }

    /// Renders one layer of slide `index` (transparent where nothing is drawn).
    pub fn render_layer(
        &mut self,
        index: usize,
        layer: Layer,
        width_px: u32,
        fonts: &FontDb,
    ) -> Result<Raster> {
        let (cx, cy) = self.slide_size();
        let w_pt = cx as f32 / EMU_PER_PT as f32;
        let h_pt = cy as f32 / EMU_PER_PT as f32;
        let width_px = width_px.clamp(1, MAX_RASTER_SIDE);
        // Callers size the image from its width, so a slide too tall for the
        // pixel budget is drawn smaller rather than given a narrower raster.
        let max_height = (MAX_RASTER_PIXELS / width_px).min(MAX_RASTER_SIDE);
        let scale = (width_px as f32 / w_pt).min(max_height as f32 / h_pt);
        let height_px = (h_pt * scale).round().clamp(1.0, max_height as f32) as u32;
        let nodes = self.display_list_at(index, layer, fonts, Some(scale))?;
        Ok(raster::rasterize_cached(
            &nodes,
            width_px,
            height_px,
            scale,
            &mut self.images,
        ))
    }
}

#[cfg(test)]
mod test;
