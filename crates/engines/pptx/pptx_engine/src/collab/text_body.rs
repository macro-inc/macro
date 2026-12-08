//! A text body (`p:txBody` / `a:txBody`) as rich text, for sharing it
//! character by character (the `pptxText` layout, format 2).
//!
//! The body becomes its head (`a:bodyPr`, `a:lstStyle`, as written) and a
//! sequence of characters, each with the attributes that format it:
//!
//! - run text is its characters; every `a:rPr` attribute is its own
//!   attribute (`ra:b`), and every `a:rPr` child element is one too, holding
//!   its XML (`r:latin`), so two people formatting the same text in
//!   different ways both keep their change. Children the schema lets a run
//!   have only one of share an attribute (`r:fill` holds `a:solidFill` or
//!   `a:gradFill`...), so the last change wins;
//! - a field's text keeps its characters, each with `fld` = the field
//!   element without its text, so offsets match the engine's;
//! - `a:br` is `\u{b}` (as the engine indexes it), with its run properties;
//! - an equation or any other paragraph child is U+FFFC with `obj` = its XML;
//! - every paragraph, the last too, ends in `\n` with `p` = its `a:pPr` and
//!   `e` = its `a:endParaRPr`.
//!
//! Bodies this can't carry exactly stay in their shape's XML: text holding
//! the characters above, an element named in another namespace or prefix
//! than the writer uses, or Strict OOXML namespaces.
//!
//! Offsets count Unicode scalar values, like the engine's text positions;
//! [`to_utf16`] and [`from_utf16`] convert deltas to and from the UTF-16
//! counts Loro's JavaScript text uses.
//!
//! The **raw guard** keeps untouched bodies byte-identical: a body keeps the
//! XML it was read from and the hash of its canonical form, and
//! [`TextBody::guarded_xml`] writes that XML back unless the content changed.

use crate::math::OBJECT_CHAR;
use crate::math::omml::is_equation_item;
use crate::xml::{NodeId, Ns, Prefix, XmlDoc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A character's attributes.
pub type Attrs = BTreeMap<String, String>;

/// Ends a paragraph.
pub const PARAGRAPH_END: char = '\n';
/// A line break (`a:br`).
pub const LINE_BREAK: char = '\u{b}';

/// Attribute keys.
pub mod key {
    /// Prefix of run property attributes (`ra:b`).
    pub const RUN_ATTR: &str = "ra:";
    /// Prefix of run property elements (`r:solidFill`), holding their XML.
    pub const RUN_PROP: &str = "r:";
    /// A field's element without its text.
    pub const FIELD: &str = "fld";
    /// XML of an object character's element.
    pub const OBJ: &str = "obj";
    /// A paragraph end's `a:pPr`.
    pub const PARA_PROPS: &str = "p";
    /// A paragraph end's `a:endParaRPr`.
    pub const END_PROPS: &str = "e";
}

/// The order of `a:rPr` children in the schema (CT_TextCharacterProperties).
const RUN_PROP_ORDER: &[&str] = &[
    "ln",
    "noFill",
    "solidFill",
    "gradFill",
    "blipFill",
    "pattFill",
    "grpFill",
    "effectLst",
    "effectDag",
    "highlight",
    "uLnTx",
    "uLn",
    "uFillTx",
    "uFill",
    "latin",
    "ea",
    "cs",
    "sym",
    "hlinkClick",
    "hlinkMouseOver",
    "rtl",
    "extLst",
];

/// `a:rPr` children the schema allows only one of at a time (an
/// `xsd:choice`), with the attribute they share; it sorts where the
/// group's first member does.
const RUN_PROP_CHOICES: &[(&str, &[&str])] = &[
    (
        "fill",
        &[
            "noFill",
            "solidFill",
            "gradFill",
            "blipFill",
            "pattFill",
            "grpFill",
        ],
    ),
    ("effect", &["effectLst", "effectDag"]),
    ("uLn", &["uLnTx", "uLn"]),
    ("uFill", &["uFillTx", "uFill"]),
];

/// The attribute name (after [`key::RUN_PROP`]) of an `a:rPr` child.
fn run_prop_name(local: &str) -> &str {
    RUN_PROP_CHOICES
        .iter()
        .find(|(_, members)| members.contains(&local))
        .map_or(local, |(name, _)| name)
}

/// Where a run property attribute's element goes among `a:rPr`'s children.
fn run_prop_rank(name: &str) -> usize {
    let local = RUN_PROP_CHOICES
        .iter()
        .find(|(group, _)| *group == name)
        .and_then(|(_, members)| members.first().copied())
        .unwrap_or(name);
    RUN_PROP_ORDER
        .iter()
        .position(|n| *n == local)
        .unwrap_or(RUN_PROP_ORDER.len())
}

/// Characters the codec gives a meaning of its own, so they can't be text.
fn is_marker(c: char) -> bool {
    matches!(c, PARAGRAPH_END | LINE_BREAK | OBJECT_CHAR)
}

/// Strict OOXML namespaces, which the writer would replace.
const STRICT_NAMESPACES: &str = "http://purl.oclc.org/ooxml/";

/// One character and its attributes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Char {
    /// The character.
    pub ch: char,
    /// What formats it.
    pub attrs: Attrs,
}

/// A text body as rich text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextBody {
    /// The body element's qualified name (`p:txBody`, `a:txBody`).
    pub tag: String,
    /// `a:bodyPr` and `a:lstStyle` as written.
    pub head: String,
    /// The text, every paragraph ending in [`PARAGRAPH_END`].
    pub chars: Vec<Char>,
}

/// One step of a rich-text delta (the shape Loro's `applyDelta` takes).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(untagged)]
pub enum DeltaOp {
    /// Keep characters, changing the listed attributes (`None` removes one).
    Retain {
        /// How many.
        retain: usize,
        /// Attribute changes.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        attributes: BTreeMap<String, Option<String>>,
    },
    /// Insert text with exactly these attributes.
    Insert {
        /// The text.
        insert: String,
        /// Its attributes.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        attributes: Attrs,
    },
    /// Delete characters.
    Delete {
        /// How many.
        delete: usize,
    },
}

/// The namespaces a written body declares on its root, so the fragments in
/// it don't repeat them.
const BODY_NAMESPACES: &[(&str, &str)] = &[
    ("a", "http://schemas.openxmlformats.org/drawingml/2006/main"),
    (
        "p",
        "http://schemas.openxmlformats.org/presentationml/2006/main",
    ),
    (
        "r",
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
    ),
];

/// An element's XML as a fragment, without the declarations of the
/// namespaces the body root declares (kept short: it is stored per span).
fn xml_of(doc: &XmlDoc, node: NodeId) -> String {
    let mut xml = String::from_utf8_lossy(&doc.fragment(node).to_bytes()).into_owned();
    // Only the root carries inherited declarations; the root tag ends at
    // the first '>'.
    let end = xml.find('>').unwrap_or(xml.len());
    let mut tag = xml[..end].to_owned();
    for (prefix, uri) in BODY_NAMESPACES {
        tag = tag.replace(&format!(" xmlns:{prefix}=\"{uri}\""), "");
    }
    xml.replace_range(..end, &tag);
    xml
}

/// The written qualified name of an element (`a:rPr`).
fn qname(doc: &XmlDoc, node: NodeId) -> Option<String> {
    let element = doc.element(node)?;
    match &element.prefix {
        Prefix::Written(Some(prefix)) => Some(format!("{prefix}:{}", element.local)),
        Prefix::Written(None) => Some(element.local.to_string()),
        Prefix::Auto => None,
    }
}

/// Run properties as attributes; `None` when they hold something the
/// attribute scheme can't name (a prefixed attribute).
fn run_attrs(doc: &XmlDoc, r_pr: Option<NodeId>) -> Option<Attrs> {
    let mut attrs = Attrs::new();
    let Some(r_pr) = r_pr else {
        return Some(attrs);
    };
    for a in doc.attrs(r_pr) {
        if a.is_ns_decl() {
            continue;
        }
        if !matches!(a.prefix, Prefix::Written(None)) {
            return None;
        }
        attrs.insert(
            format!("{}{}", key::RUN_ATTR, a.local()),
            a.value().to_owned(),
        );
    }
    for child in doc.children(r_pr) {
        let name = format!("{}{}", key::RUN_PROP, run_prop_name(doc.local(child)));
        // Two of one choice: not a valid run to carry.
        if attrs.insert(name, xml_of(doc, child)).is_some() {
            return None;
        }
    }
    Some(attrs)
}

impl TextBody {
    /// Reads a text body; `None` when it holds something this scheme can't
    /// carry (such a body stays shared whole, with its shape).
    pub fn from_xml(doc: &XmlDoc, body: NodeId) -> Option<Self> {
        let tag = qname(doc, body)?;
        // The writer declares `p` and `a` (transitional) on the body it
        // writes, so it can only write a body named with one of them.
        let named = (tag == "p:txBody" && doc.is(body, Ns::P, "txBody"))
            || (tag == "a:txBody" && doc.is(body, Ns::A, "txBody"));
        let bytes = doc.fragment(body).to_bytes();
        if !named || String::from_utf8_lossy(&bytes).contains(STRICT_NAMESPACES) {
            return None;
        }
        let mut head = String::new();
        let mut chars = Vec::new();
        let mut in_paragraphs = false;
        for child in doc.children(body) {
            if doc.ns(child) != Ns::A {
                return None;
            }
            match doc.local(child) {
                "bodyPr" | "lstStyle" if !in_paragraphs => head.push_str(&xml_of(doc, child)),
                "p" => {
                    in_paragraphs = true;
                    read_paragraph(doc, child, &mut chars)?;
                }
                _ => return None,
            }
        }
        Some(Self { tag, head, chars })
    }

    /// Reads the body element of a standalone XML fragment.
    pub fn from_fragment(xml: &str) -> Option<Self> {
        let doc = XmlDoc::parse(xml.as_bytes(), "txBody").ok()?;
        Self::from_xml(&doc, doc.root())
    }

    /// The canonical form, the same on every peer for the same content.
    pub fn canonical(&self) -> String {
        let mut out = String::new();
        out.push_str(&self.tag);
        out.push('\u{0}');
        out.push_str(&self.head);
        for c in &self.chars {
            out.push('\u{0}');
            out.push(c.ch);
            for (k, v) in &c.attrs {
                out.push('\u{1}');
                out.push_str(k);
                out.push('\u{2}');
                out.push_str(v);
            }
        }
        out
    }

    /// The SHA-256 of the canonical form, in hex. Stored next to the raw
    /// XML, so it must never change for the same content.
    pub fn hash(&self) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(self.canonical().as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// The body's XML, written from its content.
    pub fn to_xml(&self) -> String {
        let mut out = format!("<{}", self.tag);
        // The fragments inside declare what they use; the body declares the
        // two namespaces its own elements use.
        for (prefix, uri) in BODY_NAMESPACES {
            out.push_str(&format!(" xmlns:{prefix}=\"{uri}\""));
        }
        out.push('>');
        out.push_str(&self.head);
        let mut i = 0;
        while i < self.chars.len() {
            let end = self.chars[i..]
                .iter()
                .position(|c| c.ch == PARAGRAPH_END)
                .map_or(self.chars.len(), |p| i + p);
            write_paragraph(&mut out, &self.chars[i..end], self.chars.get(end));
            i = end + 1;
        }
        // A body has at least one paragraph (concurrent deletes can empty
        // the text).
        if self.chars.is_empty() {
            out.push_str("<a:p/>");
        }
        out.push_str(&format!("</{}>", self.tag));
        out
    }

    /// The XML to write: `raw` when the content still hashes to `hash`
    /// (nothing changed it), else the content written fresh.
    pub fn guarded_xml(&self, raw: &str, hash: &str) -> String {
        if self.hash() == hash {
            raw.to_owned()
        } else {
            self.to_xml()
        }
    }

    /// The delta that turns `self`'s text into `next`'s.
    pub fn diff(&self, next: &TextBody) -> Vec<DeltaOp> {
        diff(&self.chars, &next.chars)
    }

    /// Applies a delta to the text.
    pub fn apply(&mut self, delta: &[DeltaOp]) {
        self.chars = apply(&self.chars, delta);
    }

    /// The text as a delta of inserts (what a fresh rich text holds).
    pub fn to_delta(&self) -> Vec<DeltaOp> {
        diff(&[], &self.chars)
    }
}

fn read_paragraph(doc: &XmlDoc, p: NodeId, chars: &mut Vec<Char>) -> Option<()> {
    let mut end = Attrs::new();
    for child in doc.children(p) {
        // Elements of other namespaces are kept whole, in place.
        let local = if doc.ns(child) == Ns::A {
            doc.local(child)
        } else {
            ""
        };
        match local {
            "pPr" => {
                end.insert(key::PARA_PROPS.to_owned(), xml_of(doc, child));
            }
            "endParaRPr" => {
                end.insert(key::END_PROPS.to_owned(), xml_of(doc, child));
            }
            "r" => {
                let attrs = run_attrs(doc, doc.children(child).find(|&c| doc.local(c) == "rPr"))?;
                let text = doc
                    .children(child)
                    .find(|&c| doc.local(c) == "t")
                    .map(|t| doc.text(t))
                    .unwrap_or_default();
                if text.chars().any(is_marker) {
                    return None;
                }
                for ch in text.chars() {
                    chars.push(Char {
                        ch,
                        attrs: attrs.clone(),
                    });
                }
            }
            "br" => {
                let attrs = run_attrs(doc, doc.children(child).find(|&c| doc.local(c) == "rPr"))?;
                chars.push(Char {
                    ch: LINE_BREAK,
                    attrs,
                });
            }
            "fld" if !is_equation_item(doc, child) => {
                // The writer puts the text back into an `a:fld` shell.
                if qname(doc, child).as_deref() != Some("a:fld") {
                    return None;
                }
                let text = doc
                    .children(child)
                    .find(|&c| doc.local(c) == "t")
                    .map(|t| doc.text(t))
                    .unwrap_or_default();
                // The field without its text: the text is the characters.
                let mut shell = doc.fragment(child);
                let root = shell.root();
                let t = shell.children(root).find(|&c| shell.local(c) == "t");
                if let Some(t) = t {
                    shell.detach(t);
                }
                let field = xml_of(&shell, root);
                let mut attrs = Attrs::new();
                attrs.insert(key::FIELD.to_owned(), field);
                if text.is_empty() || text.chars().any(is_marker) {
                    return None;
                }
                for ch in text.chars() {
                    chars.push(Char {
                        ch,
                        attrs: attrs.clone(),
                    });
                }
            }
            _ => {
                let mut attrs = Attrs::new();
                attrs.insert(key::OBJ.to_owned(), xml_of(doc, child));
                chars.push(Char {
                    ch: OBJECT_CHAR,
                    attrs,
                });
            }
        }
    }
    chars.push(Char {
        ch: PARAGRAPH_END,
        attrs: end,
    });
    Some(())
}

fn escape_text(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            // A parser would read a literal one back as a line feed.
            '\r' => out.push_str("&#13;"),
            _ => out.push(c),
        }
    }
}

fn escape_attr(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            // A parser would read literal ones back as spaces.
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            _ => out.push(c),
        }
    }
}

/// `<a:rPr …>…</a:rPr>` from run attributes, or nothing when there are none.
fn write_run_props(out: &mut String, attrs: &Attrs) {
    let mut props: Vec<(&str, &str)> = attrs
        .iter()
        .filter_map(|(k, v)| Some((k.strip_prefix(key::RUN_PROP)?, v.as_str())))
        .collect();
    let plain: Vec<(&str, &str)> = attrs
        .iter()
        .filter_map(|(k, v)| Some((k.strip_prefix(key::RUN_ATTR)?, v.as_str())))
        .collect();
    if props.is_empty() && plain.is_empty() {
        return;
    }
    props.sort_by(|a, b| {
        run_prop_rank(a.0)
            .cmp(&run_prop_rank(b.0))
            .then(a.0.cmp(b.0))
    });
    out.push_str("<a:rPr");
    for (name, value) in plain {
        out.push(' ');
        out.push_str(name);
        out.push_str("=\"");
        escape_attr(out, value);
        out.push('"');
    }
    if props.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for (_, xml) in props {
        out.push_str(xml);
    }
    out.push_str("</a:rPr>");
}

fn write_paragraph(out: &mut String, chars: &[Char], end: Option<&Char>) {
    out.push_str("<a:p>");
    if let Some(p_pr) = end.and_then(|e| e.attrs.get(key::PARA_PROPS)) {
        out.push_str(p_pr);
    }
    let mut i = 0;
    while i < chars.len() {
        let c = &chars[i];
        if c.ch == LINE_BREAK && !c.attrs.contains_key(key::FIELD) {
            out.push_str("<a:br>");
            write_run_props(out, &c.attrs);
            out.push_str("</a:br>");
            i += 1;
            continue;
        }
        if let Some(obj) = c.attrs.get(key::OBJ) {
            out.push_str(obj);
            i += 1;
            continue;
        }
        // A run (or field): the longest stretch of plain characters with the
        // same attributes.
        let len = chars[i..]
            .iter()
            .take_while(|o| o.attrs == c.attrs && o.ch != LINE_BREAK)
            .count()
            .max(1);
        let text: String = chars[i..i + len].iter().map(|o| o.ch).collect();
        if let Some(field) = c.attrs.get(key::FIELD) {
            write_field(out, field, &text);
        } else {
            out.push_str("<a:r>");
            write_run_props(out, &c.attrs);
            out.push_str("<a:t>");
            escape_text(out, &text);
            out.push_str("</a:t></a:r>");
        }
        i += len;
    }
    if let Some(e) = end.and_then(|e| e.attrs.get(key::END_PROPS)) {
        out.push_str(e);
    }
    out.push_str("</a:p>");
}

/// A field element with its text put back (after its properties).
fn write_field(out: &mut String, shell: &str, text: &str) {
    let mut t = String::from("<a:t>");
    escape_text(&mut t, text);
    t.push_str("</a:t>");
    // The shell is `<a:fld …>[<a:rPr/>][<a:pPr/>]</a:fld>` or `<a:fld …/>`.
    if let Some(open) = shell.strip_suffix("/>") {
        out.push_str(open);
        out.push('>');
        out.push_str(&t);
        out.push_str("</a:fld>");
    } else if let Some(body) = shell.strip_suffix("</a:fld>") {
        out.push_str(body);
        out.push_str(&t);
        out.push_str("</a:fld>");
    } else {
        out.push_str(shell);
    }
}

/// Groups characters into `(text, attrs)` spans.
fn spans(chars: &[Char]) -> Vec<(String, &Attrs)> {
    let mut out: Vec<(String, &Attrs)> = Vec::new();
    for c in chars {
        match out.last_mut() {
            Some((text, attrs)) if *attrs == &c.attrs => text.push(c.ch),
            _ => out.push((c.ch.to_string(), &c.attrs)),
        }
    }
    out
}

fn attr_changes(old: &Attrs, new: &Attrs) -> BTreeMap<String, Option<String>> {
    let mut changes = BTreeMap::new();
    for (k, v) in new {
        if old.get(k) != Some(v) {
            changes.insert(k.clone(), Some(v.clone()));
        }
    }
    for k in old.keys() {
        if !new.contains_key(k) {
            changes.insert(k.clone(), None);
        }
    }
    changes
}

fn push_retain(out: &mut Vec<DeltaOp>, n: usize, attributes: BTreeMap<String, Option<String>>) {
    if n == 0 {
        return;
    }
    if let Some(DeltaOp::Retain {
        retain,
        attributes: last,
    }) = out.last_mut()
        && *last == attributes
    {
        *retain += n;
        return;
    }
    out.push(DeltaOp::Retain {
        retain: n,
        attributes,
    });
}

/// Retains over a stretch present in both texts, carrying formatting changes.
fn retain_stretch(out: &mut Vec<DeltaOp>, old: &[Char], new: &[Char]) {
    for (o, n) in old.iter().zip(new) {
        push_retain(out, 1, attr_changes(&o.attrs, &n.attrs));
    }
}

/// The minimal delta from `old` to `new`: the shared prefix and suffix (by
/// character) are kept, with any formatting changes, and the middle replaced.
pub fn diff(old: &[Char], new: &[Char]) -> Vec<DeltaOp> {
    let prefix = old
        .iter()
        .zip(new)
        .take_while(|(a, b)| a.ch == b.ch)
        .count();
    let max_suffix = old.len().min(new.len()) - prefix;
    let suffix = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(max_suffix)
        .take_while(|(a, b)| a.ch == b.ch)
        .count();
    let mut out = Vec::new();
    retain_stretch(&mut out, &old[..prefix], &new[..prefix]);
    let removed = old.len() - prefix - suffix;
    if removed > 0 {
        out.push(DeltaOp::Delete { delete: removed });
    }
    for (text, attrs) in spans(&new[prefix..new.len() - suffix]) {
        out.push(DeltaOp::Insert {
            insert: text,
            attributes: attrs.clone(),
        });
    }
    retain_stretch(
        &mut out,
        &old[old.len() - suffix..],
        &new[new.len() - suffix..],
    );
    // Trailing retains without changes say nothing.
    while let Some(DeltaOp::Retain { attributes, .. }) = out.last() {
        if !attributes.is_empty() {
            break;
        }
        out.pop();
    }
    out
}

/// Applies a delta to characters.
pub fn apply(chars: &[Char], delta: &[DeltaOp]) -> Vec<Char> {
    let mut out = Vec::with_capacity(chars.len());
    let mut at: usize = 0;
    for op in delta {
        match op {
            DeltaOp::Retain { retain, attributes } => {
                for c in chars.iter().skip(at).take(*retain) {
                    let mut c = c.clone();
                    for (k, v) in attributes {
                        match v {
                            Some(v) => {
                                c.attrs.insert(k.clone(), v.clone());
                            }
                            None => {
                                c.attrs.remove(k);
                            }
                        }
                    }
                    out.push(c);
                }
                at = at.saturating_add(*retain);
            }
            DeltaOp::Insert { insert, attributes } => {
                out.extend(insert.chars().map(|ch| Char {
                    ch,
                    attrs: attributes.clone(),
                }));
            }
            DeltaOp::Delete { delete } => at = at.saturating_add(*delete),
        }
    }
    out.extend(chars.iter().skip(at).cloned());
    out
}

/// A delta over `base` with its counts in UTF-16 code units.
pub fn to_utf16(base: &[Char], delta: &[DeltaOp]) -> Vec<DeltaOp> {
    let units = |chars: &[Char]| chars.iter().map(|c| c.ch.len_utf16()).sum::<usize>();
    let mut at: usize = 0;
    delta
        .iter()
        .map(|op| match op {
            DeltaOp::Retain { retain, attributes } => {
                let end = at.saturating_add(*retain).min(base.len());
                let n = units(&base[at.min(end)..end]);
                at = end;
                DeltaOp::Retain {
                    retain: n,
                    attributes: attributes.clone(),
                }
            }
            DeltaOp::Delete { delete } => {
                let end = at.saturating_add(*delete).min(base.len());
                let n = units(&base[at.min(end)..end]);
                at = end;
                DeltaOp::Delete { delete: n }
            }
            DeltaOp::Insert { .. } => op.clone(),
        })
        .collect()
}

/// A delta over `base` whose counts are UTF-16 code units, with its counts
/// in characters; `None` when a count runs past the text or splits a
/// character.
pub fn from_utf16(base: &[Char], delta: &[DeltaOp]) -> Option<Vec<DeltaOp>> {
    let mut at = 0;
    // Characters from `at` covering exactly `units` code units.
    let mut take = |units: usize| -> Option<usize> {
        let start = at;
        let mut covered = 0;
        while covered < units {
            covered += base.get(at)?.ch.len_utf16();
            at += 1;
        }
        (covered == units).then_some(at - start)
    };
    delta
        .iter()
        .map(|op| {
            Some(match op {
                DeltaOp::Retain { retain, attributes } => DeltaOp::Retain {
                    retain: take(*retain)?,
                    attributes: attributes.clone(),
                },
                DeltaOp::Delete { delete } => DeltaOp::Delete {
                    delete: take(*delete)?,
                },
                DeltaOp::Insert { .. } => op.clone(),
            })
        })
        .collect()
}

#[cfg(test)]
mod test;
