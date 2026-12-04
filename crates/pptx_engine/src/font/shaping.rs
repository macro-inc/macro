//! OpenType shaping through harfrust: a run's characters become the glyphs
//! the face's GSUB and GPOS tables choose (ligatures, contextual forms, mark
//! positioning, Arabic joining, Indic reordering) instead of one glyph per
//! character.
//!
//! harfrust reads the face with `read-fonts`, the parser `skrifa` already
//! brings, so shaping adds no second font parser to the wasm module.

use super::{FaceId, FontDb};
use harfrust::{
    Buffer, Direction, Feature, Font, Script, ShapeOptions, ShapePlan, ShaperFont, Tag,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// One positioned glyph of a shaped run. Advances and offsets are in em units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapedGlyph {
    /// Glyph id in the face.
    pub glyph: u16,
    /// Byte offset in the shaped text of the cluster this glyph belongs to.
    pub cluster: u32,
    /// Horizontal advance.
    pub advance: f32,
    /// Offset from the pen position, x to the right.
    pub x_offset: f32,
    /// Offset from the baseline, y up.
    pub y_offset: f32,
}

/// A shaped run, in visual order (left to right).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shaped {
    /// Glyphs left to right.
    pub glyphs: Vec<ShapedGlyph>,
    /// Whether the run was shaped right to left: its glyphs are then in
    /// reverse logical order.
    pub rtl: bool,
}

/// Shaping state kept per database: faces parsed for harfrust and compiled
/// shaping plans.
#[derive(Default)]
pub(super) struct ShapingCache {
    fonts: Mutex<HashMap<u32, Font>>,
    plans: Mutex<HashMap<PlanKey, Arc<ShapePlan>>>,
}

/// The direction a run is shaped in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RunDirection {
    /// From the run's first strong character (no bidi pass ran).
    Guess,
    /// Left to right (an even embedding level).
    LeftToRight,
    /// Right to left (an odd embedding level).
    RightToLeft,
}

/// Which optional typographic features a run uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ShapeFeatures {
    /// Pair kerning (`kern`).
    pub kern: bool,
    /// Discretionary typography: standard and contextual ligatures and
    /// contextual alternates (`liga`, `clig`, `calt`). Required forms
    /// (Arabic joining, `rlig`, marks) always apply. Word leaves these off
    /// unless a run turns them on; PowerPoint applies them.
    pub ligatures: bool,
}

/// A plan depends on the face, the run's script and direction, and the
/// features asked for.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct PlanKey {
    face: u32,
    script: Option<Script>,
    rtl: bool,
    features: ShapeFeatures,
}

const KERN: Tag = Tag::new(b"kern");
const LIGATURES: [Tag; 3] = [Tag::new(b"liga"), Tag::new(b"clig"), Tag::new(b"calt")];

impl FontDb {
    /// The face prepared for harfrust, at its variable-font instance.
    fn shaping_font(&self, id: FaceId) -> Option<Font> {
        if let Some(font) = self
            .shaping
            .fonts
            .lock()
            .ok()
            .and_then(|m| m.get(&id.0).cloned())
        {
            return Some(font);
        }
        let face = self.faces.get(id.0 as usize)?;
        let data: Arc<dyn AsRef<[u8]> + Send + Sync> = face.data.clone();
        let mut font = Font::new(data, face.index)?;
        let coords = face.location.coords();
        if !coords.is_empty() {
            font = font
                .instance_builder()
                .normalized_coords(coords.iter().copied())
                .build();
        }
        if let Ok(mut m) = self.shaping.fonts.lock() {
            m.insert(id.0, font.clone());
        }
        Some(font)
    }

    /// Shapes `text` with `face`'s OpenType layout tables in `direction`,
    /// guessing its script.
    pub fn shape(
        &self,
        id: FaceId,
        text: &str,
        direction: RunDirection,
        wanted: ShapeFeatures,
    ) -> Option<Shaped> {
        let font = self.shaping_font(id)?;
        let mut buffer = Buffer::new();
        buffer.push_str(text);
        match direction {
            RunDirection::Guess => {}
            RunDirection::LeftToRight => buffer.set_direction(Direction::LeftToRight),
            RunDirection::RightToLeft => buffer.set_direction(Direction::RightToLeft),
        }
        buffer.guess_segment_properties();
        let direction = buffer.direction();
        let rtl = direction == Direction::RightToLeft;
        let mut features: Vec<Feature> = Vec::new();
        if !wanted.kern {
            features.push(Feature::new(KERN, 0, ..));
        }
        if !wanted.ligatures {
            features.extend(LIGATURES.iter().map(|&tag| Feature::new(tag, 0, ..)));
        }
        let features = features.as_slice();
        let key = PlanKey {
            face: id.0,
            script: buffer.script(),
            rtl,
            features: wanted,
        };
        let plan = self.shaping.plans.lock().ok()?.get(&key).cloned();
        let plan = match plan {
            Some(plan) => plan,
            None => {
                let plan = Arc::new(ShapePlan::new(
                    &font,
                    direction,
                    buffer.script(),
                    None,
                    features,
                ));
                if let Ok(mut m) = self.shaping.plans.lock() {
                    m.insert(key, Arc::clone(&plan));
                }
                plan
            }
        };
        let shaper = ShaperFont::new(&font);
        harfrust::shape(
            &shaper,
            &mut buffer,
            ShapeOptions::new().plan(Some(&plan)).features(features),
        )
        .ok()?;
        let upem = f32::from(font.units_per_em().max(1));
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

#[cfg(test)]
mod test;
