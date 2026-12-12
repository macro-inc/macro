//! Pure `quick-xml` SpreadsheetML parsers and byte-exact surgical XML rewriters.
//!
//! Tracks active XML namespace stacks (including inherited depth-0 snapshots), handles
//! `<mc:AlternateContent>` with single-Choice skipping, strips illegal XML 1.0 control
//! characters on serialization, and preserves exact UTF-8 byte spans so untouched parts
//! and untouched XML fragments remain byte-for-byte identical.

mod shared_strings;
mod workbook;
mod worksheet;
mod worksheet_write;

use quick_xml::XmlVersion;
use quick_xml::events::{BytesRef, BytesStart};

use crate::error::SheetsError;
use crate::types::{MC_NS, SML_NS, SML_NS_STRICT};

pub use shared_strings::parse_shared_strings;
pub(crate) use workbook::rewrite_workbook_sheets;
pub use workbook::{ParsedWorkbook, WorkbookSheetRef, parse_workbook_sheets};
pub use worksheet::{ParsedCell, ParsedWorksheet, parse_worksheet_cells};
pub use worksheet_write::blank_worksheet_xml;
pub(crate) use worksheet_write::rewrite_worksheet_xml;

const UTF8_BOM_CHAR: char = '\u{FEFF}';

#[derive(Clone, Debug)]
pub(crate) struct NsScope {
    depth: usize,
    prefix: Option<String>,
    uri: String,
}

#[derive(Clone, Debug)]
pub(crate) struct AltContentFrame {
    pub depth: usize,
    pub saw_choice: bool,
    pub skip_depth: Option<usize>,
}

pub(crate) fn is_alt_skipping(alt_stack: &[AltContentFrame]) -> bool {
    alt_stack.iter().any(|f| f.skip_depth.is_some())
}

pub(crate) fn handle_alt_content_start(
    e: &BytesStart<'_>,
    depth: usize,
    ns_stack: &[NsScope],
    alt_stack: &mut Vec<AltContentFrame>,
    part: &str,
) -> Result<bool, SheetsError> {
    if is_alt_skipping(alt_stack) {
        return Ok(false);
    }
    if resolve_element_ns(e, ns_stack, part)? != Some(MC_NS) {
        return Ok(false);
    }
    let local = e.local_name();
    if local.as_ref() == b"AlternateContent" {
        alt_stack.push(AltContentFrame {
            depth,
            saw_choice: false,
            skip_depth: None,
        });
        return Ok(true);
    }
    if let Some(frame) = alt_stack.last_mut()
        && depth == frame.depth + 1
    {
        match local.as_ref() {
            b"Choice" => {
                if frame.saw_choice {
                    frame.skip_depth = Some(depth);
                } else {
                    frame.saw_choice = true;
                }
                return Ok(true);
            }
            b"Fallback" => {
                if frame.saw_choice {
                    frame.skip_depth = Some(depth);
                }
                return Ok(true);
            }
            _ => {}
        }
    }
    Ok(false)
}

pub(crate) fn handle_alt_content_empty(
    e: &BytesStart<'_>,
    depth: usize,
    ns_stack: &[NsScope],
    alt_stack: &mut [AltContentFrame],
    part: &str,
) -> Result<bool, SheetsError> {
    if is_alt_skipping(alt_stack) {
        return Ok(false);
    }
    if resolve_element_ns(e, ns_stack, part)? != Some(MC_NS) {
        return Ok(false);
    }
    if let Some(frame) = alt_stack.last_mut()
        && depth == frame.depth
        && e.local_name().as_ref() == b"Choice"
    {
        frame.saw_choice = true;
        return Ok(true);
    }
    Ok(false)
}

pub(crate) fn handle_alt_content_end(depth: usize, alt_stack: &mut Vec<AltContentFrame>) -> bool {
    let mut was_skipping = false;
    if let Some(frame) = alt_stack.last_mut()
        && let Some(skip_d) = frame.skip_depth
    {
        was_skipping = true;
        if depth == skip_d {
            frame.skip_depth = None;
        }
    }
    if alt_stack.last().is_some_and(|f| f.depth == depth) {
        alt_stack.pop();
    }
    was_skipping
}

pub(crate) fn push_ns_decls(
    e: &BytesStart<'_>,
    depth: usize,
    stack: &mut Vec<NsScope>,
    part: &str,
) -> Result<(), SheetsError> {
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
) -> Result<Option<&'a str>, SheetsError> {
    let qname = element_qname(e, part)?;
    let prefix = prefix_of_qname(&qname);
    Ok(resolve_prefix(stack, prefix))
}

pub(crate) fn find_prefix_for_uris<'a>(
    stack: &'a [NsScope],
    uris: &[&str],
) -> Option<Option<&'a str>> {
    for scope in stack.iter().rev() {
        if uris.contains(&scope.uri.as_str())
            && resolve_prefix(stack, scope.prefix.as_deref()) == Some(scope.uri.as_str())
        {
            return Some(scope.prefix.as_deref());
        }
    }
    None
}

pub(crate) fn collect_xmlns_attrs(e: &BytesStart<'_>, part: &str) -> Result<String, SheetsError> {
    let mut out = String::new();
    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|err| xml_err(part, err.to_string()))?;
        let key_str =
            std::str::from_utf8(attr.key.as_ref()).map_err(|err| xml_err(part, err.to_string()))?;
        if key_str == "xmlns" || key_str.starts_with("xmlns:") {
            let val = attr_value(&attr, part)?;
            out.push(' ');
            out.push_str(key_str);
            out.push_str("=\"");
            escape_xml_attr(&mut out, &val);
            out.push('"');
        }
    }
    Ok(out)
}

pub(crate) fn is_sml_ns(ns: Option<&str>) -> bool {
    matches!(ns, Some(SML_NS) | Some(SML_NS_STRICT))
}

pub(crate) fn strip_bom(xml: &str) -> (usize, &str) {
    match xml.strip_prefix(UTF8_BOM_CHAR) {
        Some(rest) => (UTF8_BOM_CHAR.len_utf8(), rest),
        None => (0, xml),
    }
}

pub(crate) fn xml_err(part: &str, message: impl Into<String>) -> SheetsError {
    SheetsError::Xml {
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
) -> Result<String, SheetsError> {
    attr.normalized_value(XmlVersion::Implicit1_0)
        .map(std::borrow::Cow::into_owned)
        .map_err(|err| xml_err(part, err.to_string()))
}

pub(crate) fn element_qname(e: &BytesStart<'_>, part: &str) -> Result<String, SheetsError> {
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

/// Splices non-overlapping byte-span replacements into `raw_xml`, leaving every byte
/// outside those spans byte-for-byte identical.
pub(crate) fn splice_spans(raw_xml: &str, replacements: &[(usize, usize, String)]) -> String {
    if replacements.is_empty() {
        return raw_xml.to_owned();
    }
    let mut sorted: Vec<&(usize, usize, String)> = replacements.iter().collect();
    sorted.sort_by_key(|(start, _, _)| *start);

    let mut out = String::with_capacity(raw_xml.len());
    let mut cursor: usize = 0;
    for (start, end, replacement) in sorted {
        debug_assert!(*start >= cursor && *end >= *start && *end <= raw_xml.len());
        out.push_str(&raw_xml[cursor..*start]);
        out.push_str(replacement);
        cursor = *end;
    }
    out.push_str(&raw_xml[cursor..]);
    out
}

#[cfg(test)]
mod test;
