//! OpenType shaping through harfrust (MACRO-8053 evaluation, behind the
//! `shaping` feature): ligatures, contextual alternates, mark positioning,
//! Arabic joining and Indic reordering come from the face's GSUB and GPOS
//! instead of the engine's one-glyph-per-character layout.

use super::{FaceId, FontDb};
use harfrust::{Buffer, Direction, Feature, Font, ShapeOptions, ShaperFont, Tag};

/// One positioned glyph of a shaped run. Advances and offsets are in em units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapedGlyph {
    /// Glyph id in the face.
    pub glyph: u16,
    /// Byte offset in the shaped text of the cluster this glyph belongs to.
    pub cluster: u32,
    /// Horizontal advance.
    pub advance: f32,
    /// Offset from the pen position (x right, y up).
    pub x_offset: f32,
    /// Vertical offset from the baseline (up).
    pub y_offset: f32,
}

/// A shaped run, in visual order.
#[derive(Clone, Debug, Default)]
pub struct Shaped {
    /// Glyphs left to right.
    pub glyphs: Vec<ShapedGlyph>,
    /// Whether the run was shaped right to left (glyphs are then in reverse
    /// logical order).
    pub rtl: bool,
}

impl FontDb {
    fn shaping_font(&self, id: FaceId) -> Option<Font> {
        if let Some(font) = self
            .shaping_fonts
            .lock()
            .ok()
            .and_then(|m| m.get(&id.0).cloned())
        {
            return Some(font);
        }
        let face = self.faces.get(id.0 as usize)?;
        let data: std::sync::Arc<dyn AsRef<[u8]> + Send + Sync> = face.data.clone();
        let font = Font::new(data, face.index)?;
        if let Ok(mut m) = self.shaping_fonts.lock() {
            m.insert(id.0, font.clone());
        }
        Some(font)
    }

    /// Shapes `text` with `face`'s OpenType layout tables. `kern` turns pair
    /// kerning on or off. Direction and script are guessed from the text.
    pub fn shape(&self, id: FaceId, text: &str, kern: bool) -> Option<Shaped> {
        let font = self.shaping_font(id)?;
        let shaper = ShaperFont::new(&font);
        let upem = f32::from(font.units_per_em().max(1));
        let mut buffer = Buffer::new();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        let rtl = buffer.direction() == Direction::RightToLeft;
        let features = if kern {
            Vec::new()
        } else {
            vec![Feature::new(Tag::new(b"kern"), 0, ..)]
        };
        harfrust::shape(&shaper, &mut buffer, ShapeOptions::new().features(&features)).ok()?;
        let glyphs = buffer
            .glyph_infos()
            .iter()
            .zip(buffer.glyph_positions())
            .map(|(info, pos)| ShapedGlyph {
                glyph: u16::try_from(info.glyph_id).unwrap_or(0),
                cluster: info.cluster,
                advance: pos.x_advance as f32 / upem,
                x_offset: pos.x_offset as f32 / upem,
                y_offset: pos.y_offset as f32 / upem,
            })
            .collect();
        Some(Shaped { glyphs, rtl })
    }
}
