//! Pure `quick-xml` WordprocessingML parsers (styles, numbering, `<w:body>`) and
//! surgical block XML serializers.
//!
//! Tracks namespace stacks, skips `<mc:Fallback>` when `<mc:Choice>` is present, preserves
//! exact UTF-8 byte spans for per-block [`opc_core::RawGuard`] passthrough, and strips
//! illegal XML 1.0 control characters on serialization.

mod blocks;
mod body;
mod serialize;

use std::collections::HashMap;

use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use crate::error::WordError;
use crate::types::{HeadingLevel, WML_NS, WML_NS_STRICT};

pub use body::{ParsedBodyBlock, ParsedDocumentBody, parse_document_body};
pub(crate) use serialize::{SerializeCtx, serialize_block_xml};

const UTF8_BOM_CHAR: char = '\u{FEFF}';

/// Style lookup index parsed from `/word/styles.xml` (styleId -> heading/quote/code metadata).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StylesIndex {
    /// Style id (lowercased) -> resolved [`StyleRole`].
    roles: HashMap<String, StyleRole>,
}

/// Semantic role inferred from a WordprocessingML paragraph style definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleRole {
    /// Heading level 1..=6.
    Heading(HeadingLevel),
    /// Block quote style.
    Quote,
    /// Monospace / source code block style.
    CodeBlock,
}

impl StylesIndex {
    /// Parses a `/word/styles.xml` part into a [`StylesIndex`].
    pub fn parse(xml: &str, part: &str) -> Result<Self, WordError> {
        let (_, body) = strip_bom(xml);
        let mut reader = Reader::from_str(body);
        reader.config_mut().trim_text(false);

        let mut depth: usize = 0;
        let mut ns_stack: Vec<NsScope> = Vec::new();
        let mut roles = HashMap::new();

        let mut active_style_depth: Option<usize> = None;
        let mut active_style_id: Option<String> = None;
        let mut active_style_name: Option<String> = None;
        let mut active_outline_lvl: Option<u8> = None;

        loop {
            match reader.read_event() {
                Ok(Event::Start(e)) => {
                    depth += 1;
                    push_ns_decls(&e, depth, &mut ns_stack, part)?;
                    let local = e.local_name();
                    let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;

                    if is_wml_ns(elem_ns)
                        && local.as_ref() == b"style"
                        && active_style_depth.is_none()
                    {
                        if is_paragraph_style(&e, &ns_stack, part)? {
                            active_style_depth = Some(depth);
                            active_style_id = read_wml_attr(&e, b"styleId", &ns_stack, part)?;
                            active_style_name = None;
                            active_outline_lvl = None;
                        }
                    } else if active_style_depth.is_some() && is_wml_ns(elem_ns) {
                        inspect_style_child(
                            &e,
                            &ns_stack,
                            part,
                            &mut active_style_name,
                            &mut active_outline_lvl,
                        )?;
                    }
                }
                Ok(Event::Empty(e)) => {
                    let empty_depth = depth + 1;
                    push_ns_decls(&e, empty_depth, &mut ns_stack, part)?;
                    let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;
                    if active_style_depth.is_some() && is_wml_ns(elem_ns) {
                        inspect_style_child(
                            &e,
                            &ns_stack,
                            part,
                            &mut active_style_name,
                            &mut active_outline_lvl,
                        )?;
                    }
                    pop_ns_decls(&mut ns_stack, empty_depth);
                }
                Ok(Event::End(_)) => {
                    if active_style_depth == Some(depth) {
                        if let Some(style_id) = active_style_id.take()
                            && let Some(role) = infer_style_role(
                                &style_id,
                                active_style_name.as_deref(),
                                active_outline_lvl,
                            )
                        {
                            roles.insert(style_id.to_ascii_lowercase(), role);
                        }
                        active_style_depth = None;
                        active_style_name = None;
                        active_outline_lvl = None;
                    }
                    pop_ns_decls(&mut ns_stack, depth);
                    depth = depth
                        .checked_sub(1)
                        .ok_or_else(|| xml_err(part, "unexpected closing XML tag"))?;
                }
                Ok(Event::Eof) => break,
                Err(err) => return Err(xml_err(part, err.to_string())),
                _ => {}
            }
        }

        Ok(Self { roles })
    }

    /// Resolves the semantic [`StyleRole`] of a paragraph `w:pStyle/@w:val` identifier.
    pub fn resolve(&self, style_id: &str) -> Option<StyleRole> {
        if let Some(&role) = self.roles.get(&style_id.to_ascii_lowercase()) {
            return Some(role);
        }
        infer_style_role(style_id, None, None)
    }
}

fn is_paragraph_style(
    e: &BytesStart<'_>,
    ns_stack: &[NsScope],
    part: &str,
) -> Result<bool, WordError> {
    match read_wml_attr(e, b"type", ns_stack, part)? {
        Some(t) => Ok(t.eq_ignore_ascii_case("paragraph")),
        None => Ok(true),
    }
}

fn inspect_style_child(
    e: &BytesStart<'_>,
    ns_stack: &[NsScope],
    part: &str,
    name: &mut Option<String>,
    outline_lvl: &mut Option<u8>,
) -> Result<(), WordError> {
    match e.local_name().as_ref() {
        b"name" => {
            if let Some(val) = read_wml_attr(e, b"val", ns_stack, part)? {
                *name = Some(val);
            }
        }
        b"outlineLvl" => {
            if let Some(val) = read_wml_attr(e, b"val", ns_stack, part)?
                && let Ok(parsed) = val.parse::<u8>()
            {
                *outline_lvl = Some(parsed);
            }
        }
        _ => {}
    }
    Ok(())
}

/// Infers a [`StyleRole`] from a style's `styleId`, display `name`, and optional `outlineLvl`.
pub(crate) fn infer_style_role(
    style_id: &str,
    style_name: Option<&str>,
    outline_lvl: Option<u8>,
) -> Option<StyleRole> {
    for candidate in [Some(style_id), style_name].into_iter().flatten() {
        let normalized: String = candidate
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
            .map(|c| c.to_ascii_lowercase())
            .collect();
        if let Some(rest) = normalized.strip_prefix("heading")
            && let Ok(lvl) = rest.parse::<u8>()
            && let Ok(heading) = HeadingLevel::new(lvl)
        {
            return Some(StyleRole::Heading(heading));
        }
        if normalized == "title" {
            return Some(StyleRole::Heading(HeadingLevel::H1));
        }
        if normalized == "subtitle" {
            return Some(StyleRole::Heading(HeadingLevel::H2));
        }
        if matches!(
            normalized.as_str(),
            "quote" | "intensequote" | "blockquote" | "blocktext"
        ) {
            return Some(StyleRole::Quote);
        }
        if matches!(
            normalized.as_str(),
            "code" | "codeblock" | "sourcecode" | "macrotext" | "htmlpreformatted"
        ) {
            return Some(StyleRole::CodeBlock);
        }
    }

    if let Some(lvl) = outline_lvl
        && let Ok(heading) = HeadingLevel::new(lvl.saturating_add(1))
    {
        return Some(StyleRole::Heading(heading));
    }

    None
}

/// Numbering definition index parsed from `/word/numbering.xml`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NumberingIndex {
    /// `numId` -> `abstractNumId`.
    num_to_abstract: HashMap<String, String>,
    /// `(abstractNumId, ilvl)` -> `(ordered, marker)`.
    abstract_levels: HashMap<(String, u8), (bool, String)>,
}

impl NumberingIndex {
    /// Parses `/word/numbering.xml` into a [`NumberingIndex`].
    pub fn parse(xml: &str, part: &str) -> Result<Self, WordError> {
        let (_, body) = strip_bom(xml);
        let mut reader = Reader::from_str(body);
        reader.config_mut().trim_text(false);

        let mut depth: usize = 0;
        let mut ns_stack: Vec<NsScope> = Vec::new();
        let mut num_to_abstract = HashMap::new();
        let mut abstract_levels = HashMap::new();

        let mut active_abstract: Option<(usize, String)> = None;
        let mut active_lvl: Option<(usize, u8)> = None;
        let mut active_num: Option<(usize, String)> = None;

        loop {
            match reader.read_event() {
                Ok(Event::Start(e)) => {
                    depth += 1;
                    push_ns_decls(&e, depth, &mut ns_stack, part)?;
                    let local = e.local_name();
                    let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;
                    if !is_wml_ns(elem_ns) {
                        continue;
                    }
                    match local.as_ref() {
                        b"abstractNum" => {
                            if let Some(id) = read_wml_attr(&e, b"abstractNumId", &ns_stack, part)?
                            {
                                active_abstract = Some((depth, id));
                            }
                        }
                        b"lvl" if active_abstract.is_some() => {
                            if let Some(raw_ilvl) = read_wml_attr(&e, b"ilvl", &ns_stack, part)?
                                && let Ok(ilvl) = raw_ilvl.parse::<u8>()
                            {
                                active_lvl = Some((depth, ilvl));
                            }
                        }
                        b"num" => {
                            if let Some(id) = read_wml_attr(&e, b"numId", &ns_stack, part)? {
                                active_num = Some((depth, id));
                            }
                        }
                        b"numFmt" => {
                            if let (Some((_, abs_id)), Some((_, ilvl))) =
                                (&active_abstract, &active_lvl)
                                && let Some(fmt) = read_wml_attr(&e, b"val", &ns_stack, part)?
                            {
                                let ordered = !fmt.eq_ignore_ascii_case("bullet")
                                    && !fmt.eq_ignore_ascii_case("none");
                                let marker = if ordered { "1." } else { "-" }.to_owned();
                                abstract_levels.insert((abs_id.clone(), *ilvl), (ordered, marker));
                            }
                        }
                        b"abstractNumId" => {
                            if let Some((_, num_id)) = &active_num
                                && let Some(val) = read_wml_attr(&e, b"val", &ns_stack, part)?
                            {
                                num_to_abstract.insert(num_id.clone(), val);
                            }
                        }
                        _ => {}
                    }
                }
                Ok(Event::Empty(e)) => {
                    let empty_depth = depth + 1;
                    push_ns_decls(&e, empty_depth, &mut ns_stack, part)?;
                    let local = e.local_name();
                    let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;
                    if is_wml_ns(elem_ns) {
                        match local.as_ref() {
                            b"numFmt" => {
                                if let (Some((_, abs_id)), Some((_, ilvl))) =
                                    (&active_abstract, &active_lvl)
                                    && let Some(fmt) = read_wml_attr(&e, b"val", &ns_stack, part)?
                                {
                                    let ordered = !fmt.eq_ignore_ascii_case("bullet")
                                        && !fmt.eq_ignore_ascii_case("none");
                                    let marker = if ordered { "1." } else { "-" }.to_owned();
                                    abstract_levels
                                        .insert((abs_id.clone(), *ilvl), (ordered, marker));
                                }
                            }
                            b"abstractNumId" => {
                                if let Some((_, num_id)) = &active_num
                                    && let Some(val) = read_wml_attr(&e, b"val", &ns_stack, part)?
                                {
                                    num_to_abstract.insert(num_id.clone(), val);
                                }
                            }
                            _ => {}
                        }
                    }
                    pop_ns_decls(&mut ns_stack, empty_depth);
                }
                Ok(Event::End(_)) => {
                    if active_lvl.as_ref().is_some_and(|(d, _)| *d == depth) {
                        active_lvl = None;
                    }
                    if active_abstract.as_ref().is_some_and(|(d, _)| *d == depth) {
                        active_abstract = None;
                    }
                    if active_num.as_ref().is_some_and(|(d, _)| *d == depth) {
                        active_num = None;
                    }
                    pop_ns_decls(&mut ns_stack, depth);
                    depth = depth
                        .checked_sub(1)
                        .ok_or_else(|| xml_err(part, "unexpected closing XML tag"))?;
                }
                Ok(Event::Eof) => break,
                Err(err) => return Err(xml_err(part, err.to_string())),
                _ => {}
            }
        }

        Ok(Self {
            num_to_abstract,
            abstract_levels,
        })
    }

    /// Resolves `(ordered, marker)` for a paragraph's `(<w:numId>, <w:ilvl>)`.
    pub fn resolve(&self, num_id: &str, ilvl: u8) -> (bool, String) {
        if let Some(abs_id) = self.num_to_abstract.get(num_id)
            && let Some((ordered, marker)) = self.abstract_levels.get(&(abs_id.clone(), ilvl))
        {
            return (*ordered, marker.clone());
        }
        (false, "-".to_owned())
    }
}

#[derive(Clone, Debug)]
pub(crate) struct NsScope {
    depth: usize,
    prefix: Option<String>,
    uri: String,
}

pub(crate) fn is_wml_ns(ns: Option<&str>) -> bool {
    matches!(ns, Some(WML_NS) | Some(WML_NS_STRICT))
}

pub(crate) fn push_ns_decls(
    e: &BytesStart<'_>,
    depth: usize,
    stack: &mut Vec<NsScope>,
    part: &str,
) -> Result<(), WordError> {
    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|err| xml_err(part, err.to_string()))?;
        let key_str =
            std::str::from_utf8(attr.key.as_ref()).map_err(|err| xml_err(part, err.to_string()))?;
        if key_str == "xmlns" {
            let uri = attr_value(&attr, part)?;
            stack.push(NsScope {
                depth,
                prefix: None,
                uri,
            });
        } else if let Some(prefix) = key_str.strip_prefix("xmlns:") {
            let uri = attr_value(&attr, part)?;
            stack.push(NsScope {
                depth,
                prefix: Some(prefix.to_owned()),
                uri,
            });
        }
    }
    Ok(())
}

pub(crate) fn pop_ns_decls(stack: &mut Vec<NsScope>, depth: usize) {
    while stack.last().is_some_and(|scope| scope.depth >= depth) {
        stack.pop();
    }
}

pub(crate) fn resolve_prefix<'a>(stack: &'a [NsScope], prefix: Option<&str>) -> Option<&'a str> {
    stack
        .iter()
        .rev()
        .find(|scope| scope.prefix.as_deref() == prefix)
        .map(|scope| scope.uri.as_str())
}

pub(crate) fn resolve_element_ns<'a>(
    e: &BytesStart<'_>,
    stack: &'a [NsScope],
    part: &str,
) -> Result<Option<&'a str>, WordError> {
    let qname = element_qname(e, part)?;
    let prefix = prefix_of_qname(&qname);
    Ok(resolve_prefix(stack, prefix))
}

pub(crate) fn snapshot_ns_at_depth_zero(stack: &[NsScope]) -> Vec<NsScope> {
    stack
        .iter()
        .map(|scope| NsScope {
            depth: 0,
            prefix: scope.prefix.clone(),
            uri: scope.uri.clone(),
        })
        .collect()
}

/// Finds an active (unshadowed) namespace prefix bound to any URI in `uris`, preferring a
/// non-empty prefixed binding over the default `xmlns` when both are in scope.
pub(crate) fn find_prefix_for_uris<'a>(
    stack: &'a [NsScope],
    uris: &[&str],
) -> Option<Option<&'a str>> {
    let mut default_match: Option<Option<&'a str>> = None;
    for scope in stack.iter().rev() {
        if uris.contains(&scope.uri.as_str())
            && resolve_prefix(stack, scope.prefix.as_deref()) == Some(scope.uri.as_str())
        {
            if scope.prefix.is_some() {
                return Some(scope.prefix.as_deref());
            }
            if default_match.is_none() {
                default_match = Some(None);
            }
        }
    }
    default_match
}

/// Reads an attribute whose local name matches `local_name` and is either unprefixed or in WML NS.
pub(crate) fn read_wml_attr(
    e: &BytesStart<'_>,
    local_name: &[u8],
    ns_stack: &[NsScope],
    part: &str,
) -> Result<Option<String>, WordError> {
    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|err| xml_err(part, err.to_string()))?;
        if attr.key.local_name().as_ref() != local_name {
            continue;
        }
        match attr.key.prefix() {
            None => return Ok(Some(attr_value(&attr, part)?)),
            Some(prefix_bytes) => {
                let prefix = std::str::from_utf8(prefix_bytes.as_ref())
                    .map_err(|err| xml_err(part, err.to_string()))?;
                if is_wml_ns(resolve_prefix(ns_stack, Some(prefix))) {
                    return Ok(Some(attr_value(&attr, part)?));
                }
            }
        }
    }
    Ok(None)
}

/// Reads an attribute whose local name matches `local_name` and whose namespace prefix resolves
/// to any URI in `allowed_ns`.
pub(crate) fn read_ns_attr(
    e: &BytesStart<'_>,
    local_name: &[u8],
    allowed_ns: &[&str],
    ns_stack: &[NsScope],
    part: &str,
) -> Result<Option<String>, WordError> {
    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|err| xml_err(part, err.to_string()))?;
        if attr.key.local_name().as_ref() != local_name {
            continue;
        }
        if let Some(prefix_bytes) = attr.key.prefix() {
            let prefix = std::str::from_utf8(prefix_bytes.as_ref())
                .map_err(|err| xml_err(part, err.to_string()))?;
            if let Some(uri) = resolve_prefix(ns_stack, Some(prefix))
                && allowed_ns.contains(&uri)
            {
                return Ok(Some(attr_value(&attr, part)?));
            }
        }
    }
    Ok(None)
}

pub(crate) fn strip_bom(xml: &str) -> (usize, &str) {
    match xml.strip_prefix(UTF8_BOM_CHAR) {
        Some(rest) => (UTF8_BOM_CHAR.len_utf8(), rest),
        None => (0, xml),
    }
}

pub(crate) fn xml_err(part: &str, message: impl Into<String>) -> WordError {
    WordError::Xml {
        part: part.to_owned(),
        message: message.into(),
    }
}

pub(crate) fn decode_general_ref(e: &BytesRef<'_>) -> Result<String, String> {
    if let Ok(Some(ch)) = e.resolve_char_ref() {
        return Ok(ch.to_string());
    }
    let name = e.decode().map_err(|err| err.to_string())?;
    if let Some(resolved) = quick_xml::escape::resolve_xml_entity(name.as_ref()) {
        return Ok(resolved.to_owned());
    }
    Ok(format!("&{name};"))
}

pub(crate) fn attr_value(
    attr: &quick_xml::events::attributes::Attribute<'_>,
    part: &str,
) -> Result<String, WordError> {
    attr.normalized_value(XmlVersion::Implicit1_0)
        .map(std::borrow::Cow::into_owned)
        .map_err(|err| xml_err(part, err.to_string()))
}

pub(crate) fn element_qname(e: &BytesStart<'_>, part: &str) -> Result<String, WordError> {
    std::str::from_utf8(e.name().as_ref())
        .map(str::to_owned)
        .map_err(|err| xml_err(part, err.to_string()))
}

pub(crate) fn prefix_of_qname(qname: &str) -> Option<&str> {
    qname.split_once(':').map(|(prefix, _)| prefix)
}

pub(crate) fn qualified(prefix: &str, local: &str) -> String {
    if prefix.is_empty() {
        local.to_owned()
    } else {
        format!("{prefix}:{local}")
    }
}

/// Returns `true` if `ch` is permitted in XML 1.0 character data (W3C XML 1.0 §2.2).
pub(crate) fn is_valid_xml_1_0_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x09 | 0x0A | 0x0D | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF
    )
}

/// Escapes UTF-8 text for XML 1.0 character data while stripping illegal XML 1.0 control chars.
pub(crate) fn escape_xml_text(out: &mut String, text: &str) {
    for ch in text.chars() {
        if !is_valid_xml_1_0_char(ch) {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#13;"),
            _ => out.push(ch),
        }
    }
}

/// Escapes UTF-8 text for XML 1.0 double-quoted attribute values while stripping illegal chars.
pub(crate) fn escape_xml_attr(out: &mut String, text: &str) {
    for ch in text.chars() {
        if !is_valid_xml_1_0_char(ch) {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            _ => out.push(ch),
        }
    }
}

#[cfg(test)]
mod test;
