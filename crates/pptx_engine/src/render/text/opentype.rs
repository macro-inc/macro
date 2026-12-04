//! OpenType shaping of a paragraph's items (the `shaping` feature,
//! MACRO-8053): runs of characters that share a face and size are shaped
//! together, so ligatures, contextual forms, marks and complex scripts come
//! from the face instead of one glyph per character.

use super::{Item, ItemKind};
use crate::font::FontDb;
use crate::model::text::Paragraph;

/// Whether an item can join a shaped segment.
fn shapeable(it: &Item) -> bool {
    matches!(it.kind, ItemKind::Glyph | ItemKind::Space)
        && !it.upright
        && it.math.is_none()
        && it.choice.is_some()
}

/// Shapes every run of items that share a run, face and size.
pub(super) fn shape_items(fonts: &FontDb, para: &Paragraph, items: &mut [Item]) {
    let mut i = 0;
    while i < items.len() {
        if !shapeable(&items[i]) {
            i += 1;
            continue;
        }
        let face = items[i].choice.map(|c| c.face);
        let (run, size) = (items[i].run, items[i].size);
        let mut j = i + 1;
        while j < items.len()
            && shapeable(&items[j])
            && items[j].run == run
            && items[j].choice.map(|c| c.face) == face
            && items[j].size == size
        {
            j += 1;
        }
        shape_segment(fonts, para, &mut items[i..j]);
        i = j;
    }
}

fn shape_segment(fonts: &FontDb, para: &Paragraph, items: &mut [Item]) {
    let Some(choice) = items[0].choice else { return };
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
    let Some(shaped) = fonts.shape(choice.face, &text, kern) else {
        return;
    };
    let item_at = |cluster: u32| offsets.partition_point(|&o| o <= cluster).saturating_sub(1);

    // Glyphs grouped by cluster, in visual order.
    let mut clusters: Vec<(usize, Vec<(u16, f32, f32, f32)>)> = Vec::new();
    for g in &shaped.glyphs {
        let lead = item_at(g.cluster);
        let entry = (g.glyph, g.advance * size, g.x_offset * size, g.y_offset * size);
        match clusters.last_mut() {
            Some((l, gs)) if *l == lead => gs.push(entry),
            _ => clusters.push((lead, vec![entry])),
        }
    }

    // Each cluster's characters after its lead draw nothing.
    let leads: Vec<usize> = clusters.iter().map(|(l, _)| *l).collect();
    let mut order: Vec<usize> = Vec::with_capacity(items.len());
    for &lead in &leads {
        order.push(lead);
        // In logical order, the members of a cluster run up to the next
        // cluster's lead (the next larger lead index).
        let end = leads
            .iter()
            .copied()
            .filter(|&l| l > lead)
            .min()
            .unwrap_or(items.len());
        order.extend(lead + 1..end);
    }
    if order.len() != items.len() {
        return;
    }

    for (lead, glyphs) in &clusters {
        let it = &mut items[*lead];
        let mut pen = 0.0;
        let mut parts = Vec::with_capacity(glyphs.len());
        for &(glyph, advance, dx, dy) in glyphs {
            parts.push((glyph, pen + dx, dy));
            pen += advance;
        }
        it.glyph = glyphs.first().map(|g| g.0);
        it.adv = pen + props.spacing;
        it.glyph_w = it.adv;
        it.parts = Some(parts.into_boxed_slice());
    }
    for (k, it) in items.iter_mut().enumerate() {
        if !leads.contains(&k) {
            it.glyph = None;
            it.adv = 0.0;
            it.glyph_w = 0.0;
            it.parts = Some(Box::new([]));
        }
    }
    if shaped.rtl {
        // Visual order: the lines are laid out left to right.
        let mut taken: Vec<Option<Item>> = items.iter_mut().map(|it| Some(take(it))).collect();
        for (slot, k) in order.iter().enumerate() {
            if let Some(item) = taken[*k].take() {
                items[slot] = item;
            }
        }
    }
}

/// Moves an item out, leaving an empty placeholder.
fn take(it: &mut Item) -> Item {
    std::mem::replace(
        it,
        Item {
            kind: ItemKind::Space,
            src: it.src,
            run: it.run,
            choice: None,
            glyph: None,
            size: it.size,
            adv: 0.0,
            ascent: it.ascent,
            descent: it.descent,
            shift: it.shift,
            break_after: false,
            ch: ' ',
            upright: false,
            glyph_w: 0.0,
            math: None,
            parts: None,
        },
    )
}
