//! Inline pictures: storing image bytes as OPC media parts, adding image
//! relationships and content types, and building valid WordprocessingML
//! `<w:drawing><wp:inline .../></w:drawing>` snippets.

use super::clip::{ClipImage, ClipParagraph};
use crate::document::{Document, StoryTarget};
use crate::error::{Error, Result};
use crate::model::content::key;
use crate::xml::{NodeId, Ns, SnippetContext, XmlTree};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use pptx_engine::opc::{TargetMode, rel_type};
use std::collections::HashSet;

/// Largest encoded picture accepted by an edit (bytes).
const MAX_IMAGE_BYTES: usize = 25 * 1024 * 1024;
/// Largest decoded picture dimensions accepted by an edit (pixels).
const MAX_IMAGE_PIXELS: u64 = 100_000_000;
/// English Metric Units per typographic point (1 pt = 12,700 EMU).
const EMU_PER_PT: f64 = 12_700.0;

const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PIC_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PIC_URI: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";

/// An image stored in the package and related to a story part.
pub(super) struct AddedImage {
    /// Relationship id from the story's owning part.
    pub rid: String,
    /// Natural width in pixels.
    pub width: u32,
    /// Natural height in pixels.
    pub height: u32,
}

/// Decodes base64 (optionally a `data:` URL) into raw image bytes.
fn decode_base64(data: &str) -> Result<Vec<u8>> {
    let payload = data.trim();
    let payload = match payload.find("base64,") {
        Some(i) if payload.starts_with("data:") => &payload[i + "base64,".len()..],
        _ => payload,
    };
    let non_ws_len = payload.bytes().filter(|b| !b.is_ascii_whitespace()).count();
    let max_b64_len = MAX_IMAGE_BYTES.div_ceil(3).saturating_mul(4) + 4;
    if non_ws_len > max_b64_len {
        return Err(Error::InvalidEdit(format!(
            "image exceeds {} MB limit",
            MAX_IMAGE_BYTES / (1024 * 1024)
        )));
    }
    let cleaned: String = payload.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = STANDARD
        .decode(cleaned.as_bytes())
        .or_else(|_| STANDARD_NO_PAD.decode(cleaned.as_bytes()))
        .or_else(|_| URL_SAFE_NO_PAD.decode(cleaned.trim_end_matches('=').as_bytes()))
        .map_err(|e| Error::InvalidEdit(format!("image data is not valid base64: {e}")))?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(Error::InvalidEdit(format!(
            "image exceeds {} MB limit",
            MAX_IMAGE_BYTES / (1024 * 1024)
        )));
    }
    Ok(bytes)
}

/// File extension and MIME type of a supported raster picture format.
fn sniff(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("png", "image/png"))
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("jpeg", "image/jpeg"))
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(("gif", "image/gif"))
    } else {
        None
    }
}

/// Pixel dimensions parsed from a PNG, JPEG, or GIF header.
fn image_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let be32 = |b: &[u8]| u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
    match sniff(bytes)?.0 {
        "png" if bytes.len() >= 24 => Some((be32(&bytes[16..20]), be32(&bytes[20..24]))),
        "gif" if bytes.len() >= 10 => Some((
            u32::from(u16::from_le_bytes([bytes[6], bytes[7]])),
            u32::from(u16::from_le_bytes([bytes[8], bytes[9]])),
        )),
        "jpeg" => {
            let mut i = 2;
            while i + 1 < bytes.len() {
                if bytes[i] != 0xFF {
                    i += 1;
                    continue;
                }
                let marker = bytes[i + 1];
                if marker == 0xFF {
                    i += 1;
                    continue;
                }
                // Standalone markers have no length payload (TEM, RST0..7, SOI, EOI, stuffed 0x00).
                if matches!(marker, 0x00 | 0x01 | 0xD0..=0xD9) {
                    if marker == 0xD9 {
                        break;
                    }
                    i += 2;
                    continue;
                }
                if i + 4 > bytes.len() {
                    break;
                }
                let len = usize::from(u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]));
                if len < 2 || i + 2 + len > bytes.len() {
                    return None;
                }
                // Start-of-frame markers (excluding DHT, JPG, DAC).
                if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
                    if len < 7 || i + 9 > bytes.len() {
                        return None;
                    }
                    let h = u32::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
                    let w = u32::from(u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]));
                    return Some((w, h));
                }
                i += 2 + len;
            }
            None
        }
        _ => None,
    }
}

/// The OPC part whose relationships own pictures in `story`.
pub(super) fn story_part(doc: &Document, story: &StoryTarget) -> String {
    match story {
        StoryTarget::Body => doc.main_part().to_owned(),
        StoryTarget::Part(part) => part.clone(),
        StoryTarget::Note { endnote, .. } => doc
            .notes_of(*endnote)
            .part
            .clone()
            .unwrap_or_else(|| doc.main_part().to_owned()),
    }
}

/// Stores a picture in `/word/media/` (reusing identical existing bytes) and
/// relates it to `source_part`.
pub(super) fn add_image(doc: &mut Document, source_part: &str, data: &str) -> Result<AddedImage> {
    let bytes = decode_base64(data)?;
    let (ext, content_type) = sniff(&bytes).ok_or_else(|| {
        Error::InvalidEdit("unsupported image format (use PNG, JPEG, or GIF)".into())
    })?;
    let (width, height) =
        image_size(&bytes).ok_or_else(|| Error::InvalidEdit("image header is corrupt".into()))?;
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return Err(Error::InvalidEdit(format!(
            "image size {width}x{height} is not supported"
        )));
    }

    let existing = doc
        .pkg
        .part_names()
        .filter(|n| n.starts_with("/word/media/"))
        .filter(|n| doc.pkg.part_size(n) == Some(bytes.len() as u64))
        .find(|n| doc.pkg.read(n).is_ok_and(|b| *b == *bytes))
        .map(str::to_owned);

    let part = match existing {
        Some(p) => p,
        None => {
            let name = doc
                .pkg
                .unique_part_name("/word/media/image", &format!(".{ext}"));
            doc.pkg.write(&name, bytes, None);
            doc.pkg
                .content_types_mut()
                .ensure_default(ext, content_type);
            if doc.pkg.content_type(&name) != Some(content_type) {
                doc.pkg
                    .content_types_mut()
                    .set_override(&name, content_type);
            }
            name
        }
    };

    let mut rels = doc.pkg.rels(source_part)?;
    let existing_rel = rels
        .iter()
        .find(|r| {
            r.rel_type == rel_type::IMAGE
                && r.mode == TargetMode::Internal
                && rels.resolve(r) == part
        })
        .map(|r| r.id.clone());

    let rid = match existing_rel {
        Some(id) => id,
        None => {
            let id = rels.add_internal(rel_type::IMAGE, &part);
            doc.pkg.write_rels(&rels);
            if source_part == doc.main {
                doc.main_rels = std::sync::Arc::new(doc.pkg.rels(&doc.main)?);
            }
            id
        }
    };

    Ok(AddedImage { rid, width, height })
}

/// Scales natural (or requested) dimensions in points to fit within the
/// available page content box while preserving aspect ratio.
pub(super) fn fit_size_pt(
    natural_px: (u32, u32),
    requested: (Option<f32>, Option<f32>),
    max_width_pt: f32,
    max_height_pt: f32,
) -> (f32, f32) {
    let nat_w = (natural_px.0 as f32 * 0.75).max(1.0);
    let nat_h = (natural_px.1 as f32 * 0.75).max(1.0);
    let (mut w, mut h) = match requested {
        (Some(rw), Some(rh)) if rw.is_finite() && rh.is_finite() && rw > 0.0 && rh > 0.0 => {
            (rw, rh)
        }
        (Some(rw), None) if rw.is_finite() && rw > 0.0 => (rw, rw * (nat_h / nat_w)),
        (None, Some(rh)) if rh.is_finite() && rh > 0.0 => (rh * (nat_w / nat_h), rh),
        _ => (nat_w, nat_h),
    };
    let bound_w = max_width_pt.max(36.0);
    let bound_h = max_height_pt.max(36.0);
    let scale = (bound_w / w).min(bound_h / h).min(1.0);
    w = (w * scale).max(1.0);
    h = (h * scale).max(1.0);
    (w, h)
}

fn escape_xml_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Builds a self-contained inline WordprocessingML `<w:drawing>` snippet.
pub(super) fn inline_drawing_xml(
    w_prefix: &str,
    rid: &str,
    doc_pr_id: u32,
    description: &str,
    width_pt: f32,
    height_pt: f32,
) -> String {
    let drawing_tag = if w_prefix.is_empty() {
        "drawing".to_owned()
    } else {
        format!("{w_prefix}:drawing")
    };
    let cx = (f64::from(width_pt) * EMU_PER_PT).round().max(EMU_PER_PT) as i64;
    let cy = (f64::from(height_pt) * EMU_PER_PT).round().max(EMU_PER_PT) as i64;
    let name = escape_xml_attr(if description.trim().is_empty() {
        "Picture"
    } else {
        description.trim()
    });
    let safe_rid = escape_xml_attr(rid);
    format!(
        "<{drawing_tag}>\
<wp:inline xmlns:wp=\"{WP_NS}\" xmlns:a=\"{A_NS}\" xmlns:pic=\"{PIC_NS}\" xmlns:r=\"{R_NS}\" distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
<wp:extent cx=\"{cx}\" cy=\"{cy}\"/>\
<wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>\
<wp:docPr id=\"{doc_pr_id}\" name=\"{name}\" descr=\"{name}\"/>\
<wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect=\"1\"/></wp:cNvGraphicFramePr>\
<a:graphic><a:graphicData uri=\"{PIC_URI}\">\
<pic:pic>\
<pic:nvPicPr><pic:cNvPr id=\"0\" name=\"{name}\" descr=\"{name}\"/><pic:cNvPicPr/></pic:nvPicPr>\
<pic:blipFill><a:blip r:embed=\"{safe_rid}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
<pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr>\
</pic:pic>\
</a:graphicData></a:graphic>\
</wp:inline>\
</{drawing_tag}>"
    )
}

/// Allocates unique positive `wp:docPr/@id` values within a story across one
/// or more inserted/pasted drawings.
pub(super) struct DocPrIdAllocator {
    used: HashSet<u32>,
    max_id: u32,
    random: Option<std::sync::Arc<pptx_engine::opc::IdSource>>,
}

impl DocPrIdAllocator {
    pub(super) fn from_story(doc: &Document, story: &crate::model::block::Story) -> Self {
        let ctx = SnippetContext::new(doc.decls());
        let mut used = HashSet::new();
        let mut max_id = 0u32;
        for block in story.blocks() {
            for span in block.content.spans() {
                let Some(xml) = span.attrs.get(key::OBJ) else {
                    continue;
                };
                let Ok(tree) = ctx.parse(xml) else {
                    continue;
                };
                collect_doc_pr_ids(&tree, tree.root(), &mut used, &mut max_id);
            }
        }
        let random = doc.ids.lock().ok().and_then(|g| g.source().cloned());
        Self {
            used,
            max_id,
            random,
        }
    }

    pub(super) fn new(doc: &Document, story: &StoryTarget) -> Self {
        Self::from_story(doc, doc.story(story))
    }

    pub(super) fn next(&mut self) -> u32 {
        if let Some(src) = &self.random {
            for _ in 0..64 {
                let candidate = src.next_in(1..1_000_000) as u32;
                if self.used.insert(candidate) {
                    self.max_id = self.max_id.max(candidate);
                    return candidate;
                }
            }
        }
        let mut next = if self.max_id == u32::MAX {
            1
        } else {
            self.max_id + 1
        };
        let start = next;
        while !self.used.insert(next) {
            next = if next == u32::MAX { 1 } else { next + 1 };
            if next == start {
                break;
            }
        }
        self.max_id = self.max_id.max(next);
        next
    }

    /// Rewrites every `wp:docPr/@id` in an embedded drawing snippet to a fresh
    /// unique ID. Returns `None` when the snippet contains no `wp:docPr`.
    pub(super) fn renumber_drawing(&mut self, xml: &str, ctx: &SnippetContext) -> Option<String> {
        let tree = ctx.parse(xml).ok()?;
        let root_start = tree.span(tree.root()).start;
        let mut start_tags = Vec::new();
        collect_doc_pr_start_tags(&tree, tree.root(), &mut start_tags);
        if start_tags.is_empty() {
            return None;
        }
        start_tags.sort_by_key(|s| s.start);
        let mut out = xml.to_owned();
        for span in start_tags.into_iter().rev() {
            let rel_start = span.start.checked_sub(root_start)?;
            let rel_end = span.end.checked_sub(root_start)?;
            let tag = out.get(rel_start..rel_end)?;
            let fresh = self.next().to_string();
            let replaced = replace_unprefixed_attr(tag, "id", &fresh)?;
            out.replace_range(rel_start..rel_end, &replaced);
        }
        Some(out)
    }
}

/// Allocates a positive `wp:docPr/@id` not yet used anywhere in `story`.
pub(super) fn next_doc_pr_id(doc: &Document, story: &StoryTarget) -> u32 {
    DocPrIdAllocator::new(doc, story).next()
}

fn collect_doc_pr_start_tags(tree: &XmlTree, id: NodeId, out: &mut Vec<std::ops::Range<usize>>) {
    if tree.is(id, Ns::WP, "docPr") {
        let start = tree.span(id).start;
        let len = tree.start_tag(id).len();
        out.push(start..start + len);
    }
    for child in tree.children(id) {
        collect_doc_pr_start_tags(tree, child, out);
    }
}

/// Replaces (or inserts) an unprefixed XML attribute inside a single start tag,
/// scanning properly past quoted attribute values so `name=" id='1'"` or
/// `r:id="1"` are never mistaken for `id`.
fn replace_unprefixed_attr(start_tag: &str, target: &str, value: &str) -> Option<String> {
    let bytes = start_tag.as_bytes();
    if bytes.first() != Some(&b'<') || bytes.last() != Some(&b'>') {
        return None;
    }
    let self_closing = start_tag.ends_with("/>");
    let end = bytes.len() - if self_closing { 2 } else { 1 };
    let mut i = 1;
    // Skip element qname.
    while i < end && !bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let escaped = escape_xml_attr(value);
    while i < end {
        while i < end && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= end {
            break;
        }
        let name_start = i;
        while i < end && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let name = &start_tag[name_start..i];
        while i < end && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= end || bytes[i] != b'=' {
            break;
        }
        i += 1;
        while i < end && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= end || (bytes[i] != b'"' && bytes[i] != b'\'') {
            break;
        }
        let quote = bytes[i];
        let val_start = i + 1;
        i = val_start;
        while i < end && bytes[i] != quote {
            i += 1;
        }
        if i >= end {
            return None;
        }
        let val_end = i;
        i += 1;
        if name == target {
            let mut out = String::with_capacity(start_tag.len() + escaped.len());
            out.push_str(&start_tag[..val_start]);
            out.push_str(&escaped);
            out.push_str(&start_tag[val_end..]);
            return Some(out);
        }
    }
    // Attribute absent on start tag: append it cleanly before `>` / `/>`.
    let mut out = String::with_capacity(start_tag.len() + target.len() + escaped.len() + 4);
    out.push_str(&start_tag[..end]);
    out.push(' ');
    out.push_str(target);
    out.push_str("=\"");
    out.push_str(&escaped);
    out.push('"');
    out.push_str(&start_tag[end..]);
    Some(out)
}

fn collect_doc_pr_ids(tree: &XmlTree, id: NodeId, used: &mut HashSet<u32>, max_id: &mut u32) {
    if tree.is(id, Ns::WP, "docPr")
        && let Some(raw) = tree.attr(id, Ns::NONE, "id")
        && let Ok(parsed) = raw.parse::<u32>()
    {
        used.insert(parsed);
        *max_id = (*max_id).max(parsed);
    }
    for child in tree.children(id) {
        collect_doc_pr_ids(tree, child, used, max_id);
    }
}

/// Extracts raster images referenced by inline/anchored drawings in copied
/// paragraphs so pasting into another document or app preserves them.
pub(super) fn extract_clip_images(
    doc: &Document,
    story: &StoryTarget,
    paragraphs: &[ClipParagraph],
) -> Vec<ClipImage> {
    let source = story_part(doc, story);
    let Ok(rels) = doc.package().rels(&source) else {
        return Vec::new();
    };
    let ctx = SnippetContext::new(doc.decls());
    let mut out = Vec::new();
    for para in paragraphs {
        for run in &para.runs {
            let Some(xml) = run.attrs.as_ref().and_then(|a| a.get(key::OBJ)) else {
                continue;
            };
            let Ok(tree) = ctx.parse(xml) else {
                continue;
            };
            let Some(rid) = find_blip_rid(&tree, tree.root()) else {
                continue;
            };
            let Some(target) = rels.target_part(&rid) else {
                continue;
            };
            let Ok(bytes) = doc.package().read(&target) else {
                continue;
            };
            let Some((_, content_type)) = sniff(&bytes) else {
                continue;
            };
            let description = find_drawing_description(&tree, tree.root());
            out.push(ClipImage {
                data: STANDARD.encode(bytes.as_ref()),
                content_type: content_type.to_owned(),
                description,
            });
        }
    }
    out
}

fn find_blip_rid(tree: &XmlTree, id: NodeId) -> Option<String> {
    if tree.is(id, Ns::A, "blip")
        && let Some(rid) = tree
            .attr(id, Ns::R, "embed")
            .or_else(|| tree.attr(id, Ns::R, "link"))
        && !rid.is_empty()
    {
        return Some(rid.to_owned());
    }
    for child in tree.children(id) {
        if let Some(found) = find_blip_rid(tree, child) {
            return Some(found);
        }
    }
    None
}

fn find_drawing_description(tree: &XmlTree, id: NodeId) -> Option<String> {
    if tree.is(id, Ns::WP, "docPr") || tree.is(id, Ns::PIC, "cNvPr") {
        let descr = tree
            .attr(id, Ns::NONE, "descr")
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let name = tree
            .attr(id, Ns::NONE, "name")
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(found) = descr.or(name) {
            return Some(found.to_owned());
        }
    }
    for child in tree.children(id) {
        if let Some(found) = find_drawing_description(tree, child) {
            return Some(found);
        }
    }
    None
}
