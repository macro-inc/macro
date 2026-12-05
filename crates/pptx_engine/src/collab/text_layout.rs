//! The `pptxText` layout (format 2): the text bodies of slide shapes live
//! in their own rich texts, and the shape entry keeps a placeholder where
//! each body was.
//!
//! A body's key is its shape entry's key plus the `cNvPr` id of the `p:sp`
//! that owns it (`slidePart|shapeKey|spId`), so the bodies of shapes inside
//! a group get their own texts. Table cells and bodies the rich-text codec
//! can't carry stay in the shape XML.

use super::decompose::scoped;
use super::text_body::TextBody;
use super::{Entries, TextEntry};
use crate::xml::{NodeId, Ns, XmlDoc};
use std::collections::HashSet;

/// The attribute of a placeholder `p:txBody` naming its body's key within
/// the shape.
const PLACEHOLDER_ATTR: &str = "macroText";

/// What a body that vanished from the shared text reads as.
const EMPTY_BODY: &str = "<p:txBody xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\
<a:bodyPr/><a:lstStyle/><a:p/></p:txBody>";

/// One body taken out of a shape.
#[derive(Debug)]
pub(super) struct SplitBody {
    /// The body's key within its shape (the owning `p:sp`'s id).
    pub item: String,
    /// The XML it was read from.
    pub raw: String,
    /// Its content.
    pub body: TextBody,
}

/// The `p:txBody` children of `p:sp` elements in a shape fragment, in
/// document order, each with its key within the shape.
fn shape_bodies(doc: &XmlDoc) -> Vec<(NodeId, String)> {
    let mut seen = HashSet::new();
    doc.descendants(doc.root())
        .into_iter()
        .filter(|&n| doc.is(n, Ns::P, "txBody"))
        .filter_map(|body| {
            let sp = doc.parent(body).filter(|&p| doc.is(p, Ns::P, "sp"))?;
            let id = doc
                .path(sp, Ns::P, &["nvSpPr", "cNvPr"])
                .and_then(|n| doc.attr(n, "id"))
                .unwrap_or("x")
                .to_owned();
            let mut item = id.clone();
            let mut n = 2;
            while !seen.insert(item.clone()) {
                item = format!("{id}~{n}");
                n += 1;
            }
            Some((body, item))
        })
        .collect()
}

/// Takes the bodies the codec carries out of a shape fragment, leaving a
/// placeholder in place of each.
pub(super) fn split(doc: &mut XmlDoc) -> Vec<SplitBody> {
    let mut out = Vec::new();
    for (node, item) in shape_bodies(doc) {
        let raw = String::from_utf8_lossy(&doc.fragment(node).to_bytes()).into_owned();
        // Read from the stored XML, as every peer reads it back.
        let Some(body) = TextBody::from_fragment(&raw) else {
            continue;
        };
        let placeholder = doc.create_element(Ns::P, "txBody");
        doc.set_attr(placeholder, PLACEHOLDER_ATTR, &item);
        doc.insert_before(node, placeholder);
        doc.detach(node);
        out.push(SplitBody { item, raw, body });
    }
    out
}

/// The XML a shared text writes: its raw XML while its content is
/// unchanged.
pub(super) fn body_xml(entry: &TextEntry) -> String {
    entry.body.guarded_xml(&entry.raw, &entry.hash)
}

/// Puts the shared bodies back into a shape fragment stored under
/// `shape_key`. A placeholder whose text is gone gets an empty body.
pub(super) fn join(doc: &mut XmlDoc, shape_key: &str, entries: &Entries) {
    let placeholders: Vec<(NodeId, String)> = doc
        .descendants(doc.root())
        .into_iter()
        .filter(|&n| doc.is(n, Ns::P, "txBody"))
        .filter_map(|n| Some((n, doc.attr(n, PLACEHOLDER_ATTR)?.to_owned())))
        .collect();
    for (placeholder, item) in placeholders {
        let xml = entries
            .text(&scoped(shape_key, &item))
            .map_or_else(|| EMPTY_BODY.to_owned(), body_xml);
        let parsed = XmlDoc::parse(xml.as_bytes(), "txBody")
            .or_else(|_| XmlDoc::parse(EMPTY_BODY.as_bytes(), "txBody"));
        let Ok(body) = parsed else {
            continue;
        };
        let node = doc.import_verbatim(&body, body.root());
        doc.insert_before(placeholder, node);
        doc.detach(placeholder);
        doc.drop_redundant_ns_decls(node);
    }
}
