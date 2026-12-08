//! OpenType shaping of a paragraph's items. Layout builds one item per
//! character (line breaking, tabs, justification and carets all count
//! characters); this pass shapes each run of items that share a run, face,
//! size and script ([`ScriptRun`]: spaces, digits and marks join the
//! text around them) with [`FontDb::shape`] and writes the result back:
//!
//! - the first character of each cluster draws the cluster's glyphs
//!   ([`Item::parts`]);
//! - a left-to-right cluster's advance is shared out evenly over its
//!   characters, so a caret can stop inside a ligature; a right-to-left
//!   cluster's first character takes all of it, so the glyphs it draws stay
//!   over the cluster once the line is put in visual order;
//! - character spacing applies to every character.
//!
//! Runs are shaped in logical order, in the direction of their embedding
//! level; lines are put in visual order after breaking
//! ([`crate::bidi::reorder`]).

use super::{Item, ItemKind};
use crate::font::FontDb;
use crate::font::shaping::{RunDirection, ScriptRun, ShapeFeatures};
use crate::model::text::{Align, Paragraph};

/// Whether an item can join a shaped segment.
fn shapeable(it: &Item) -> bool {
    matches!(it.kind, ItemKind::Glyph | ItemKind::Space)
        && !it.upright
        && it.math.is_none()
        && it.choice.is_some()
        && (it.glyph.is_some() || it.kind == ItemKind::Space)
}

/// Shapes every run of items that share a run, face, size and script.
pub(super) fn shape_items(fonts: &FontDb, para: &Paragraph, items: &mut [Item]) {
    let mut i = 0;
    while i < items.len() {
        if !shapeable(&items[i]) {
            i += 1;
            continue;
        }
        let face = items[i].choice.map(|c| c.face);
        let (run, size, level) = (items[i].run, items[i].size, items[i].level);
        let mut script = ScriptRun::default();
        script.admits(items[i].ch);
        let mut j = i + 1;
        while j < items.len()
            && shapeable(&items[j])
            && items[j].run == run
            && items[j].choice.map(|c| c.face) == face
            && items[j].size == size
            && items[j].level == level
            && script.admits(items[j].ch)
        {
            j += 1;
        }
        shape_segment(fonts, para, &mut items[i..j]);
        i = j;
    }
}

/// A cluster of the shaped segment: the items it covers (logical order) and
/// its glyphs as (glyph, advance, x offset, y offset) in points.
struct Cluster {
    first: usize,
    end: usize,
    glyphs: Vec<(u16, f32, f32, f32)>,
}

fn shape_segment(fonts: &FontDb, para: &Paragraph, items: &mut [Item]) {
    let Some(choice) = items[0].choice else {
        return;
    };
    if !items.iter().any(|it| it.kind == ItemKind::Glyph) {
        return;
    }
    let props = &para.runs[items[0].run].props;
    let kern = props.kern > 0.0 && props.size >= props.kern;
    let size = items[0].size;
    let mut text = String::new();
    // Byte offset of each item's character in `text`.
    let mut offsets = Vec::with_capacity(items.len());
    for it in items.iter() {
        offsets.push(text.len() as u32);
        text.push(it.ch);
    }
    // Letter spacing and distributed alignment place each character on its
    // own, which a ligature (drawn whole by its first character) can't
    // follow: leave the optional ones out. Required forms still apply.
    let spread = props.spacing != 0.0 || para.props.align == Align::Distributed;
    let features = ShapeFeatures {
        kern,
        ligatures: !spread,
    };
    let direction = if items[0].level % 2 == 1 {
        RunDirection::RightToLeft
    } else {
        RunDirection::LeftToRight
    };
    let Some(shaped) = fonts.shape(choice.face, &text, direction, features) else {
        return;
    };
    let item_at = |cluster: u32| offsets.partition_point(|&o| o <= cluster).saturating_sub(1);

    // Glyphs grouped by cluster, in visual order.
    let mut clusters: Vec<Cluster> = Vec::new();
    for g in &shaped.glyphs {
        let first = item_at(g.cluster);
        let entry = (
            g.glyph,
            g.advance * size,
            g.x_offset * size,
            g.y_offset * size,
        );
        match clusters.last_mut() {
            Some(c) if c.first == first => c.glyphs.push(entry),
            _ => clusters.push(Cluster {
                first,
                end: first + 1,
                glyphs: vec![entry],
            }),
        }
    }
    // A cluster runs up to the next cluster's first character.
    let mut starts: Vec<usize> = clusters.iter().map(|c| c.first).collect();
    starts.sort_unstable();
    starts.dedup();
    if starts.len() != clusters.len() || starts.first() != Some(&0) {
        // A cluster split across non-adjacent glyphs: leave the segment as
        // laid out character by character.
        return;
    }
    for c in &mut clusters {
        let k = starts.partition_point(|&s| s <= c.first);
        c.end = starts.get(k).copied().unwrap_or(items.len());
    }

    for c in &clusters {
        let count = (c.end - c.first) as f32;
        let mut pen = 0.0;
        let mut parts = Vec::with_capacity(c.glyphs.len());
        for &(glyph, advance, dx, dy) in &c.glyphs {
            parts.push((glyph, pen + dx, dy));
            pen += advance;
        }
        for (n, k) in (c.first..c.end).enumerate() {
            let it = &mut items[k];
            let share = match (shaped.rtl, n) {
                (false, _) => pen / count,
                (true, 0) => pen,
                (true, _) => 0.0,
            };
            it.adv = share + props.spacing;
            it.glyph_w = it.adv;
            if n == 0 {
                it.glyph = c.glyphs.first().map(|g| g.0);
                it.parts = Some(std::mem::take(&mut parts).into_boxed_slice());
            } else {
                it.glyph = None;
                it.parts = Some(Box::new([]));
            }
        }
    }
}
