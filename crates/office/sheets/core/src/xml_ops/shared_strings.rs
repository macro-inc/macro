//! SpreadsheetML `sharedStrings.xml` parser (`<sst><si>...</si></sst>`).

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::error::SheetsError;
use crate::xml_ops::{
    AltContentFrame, NsScope, decode_general_ref, handle_alt_content_empty, handle_alt_content_end,
    handle_alt_content_start, is_alt_skipping, is_sml_ns, pop_ns_decls, push_ns_decls,
    resolve_element_ns, strip_bom, xml_err,
};

/// Parses `/xl/sharedStrings.xml` into an indexed table of plain UTF-8 strings.
///
/// Concatenates both direct `<t>` elements and rich-text `<r><t>` runs inside each `<si>`,
/// preserves whitespace, decodes XML entities, skips `<rPh>` phonetic ruby annotations,
/// and respects `<mc:AlternateContent>` single-Choice skipping.
pub fn parse_shared_strings(xml: &str, part: &str) -> Result<Vec<String>, SheetsError> {
    let (_, body) = strip_bom(xml);
    let mut reader = Reader::from_str(body);
    reader.config_mut().trim_text(false);

    let mut depth: usize = 0;
    let mut ns_stack: Vec<NsScope> = Vec::new();
    let mut alt_stack: Vec<AltContentFrame> = Vec::new();
    let mut sst_depth: Option<usize> = None;
    let mut active_si_depth: Option<usize> = None;
    let mut active_si_text = String::new();
    let mut in_t_depth: Option<usize> = None;
    let mut skip_rph_depth: Option<usize> = None;
    let mut strings = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                push_ns_decls(&e, depth, &mut ns_stack, part)?;

                if is_alt_skipping(&alt_stack) || skip_rph_depth.is_some() {
                    continue;
                }
                if handle_alt_content_start(&e, depth, &ns_stack, &mut alt_stack, part)? {
                    continue;
                }

                let local = e.local_name();
                let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;
                if !is_sml_ns(elem_ns) {
                    continue;
                }

                if sst_depth.is_none() && local.as_ref() == b"sst" {
                    sst_depth = Some(depth);
                } else if active_si_depth.is_none()
                    && sst_depth.is_some()
                    && local.as_ref() == b"si"
                {
                    active_si_depth = Some(depth);
                    active_si_text.clear();
                } else if active_si_depth.is_some() {
                    match local.as_ref() {
                        b"t" => in_t_depth = Some(depth),
                        b"rPh" => skip_rph_depth = Some(depth),
                        _ => {}
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                if is_alt_skipping(&alt_stack) || skip_rph_depth.is_some() {
                    continue;
                }
                let empty_depth = depth + 1;
                push_ns_decls(&e, empty_depth, &mut ns_stack, part)?;
                let handled_alt =
                    handle_alt_content_empty(&e, depth, &ns_stack, &mut alt_stack, part)?;
                if !handled_alt {
                    let local = e.local_name();
                    let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;
                    if is_sml_ns(elem_ns)
                        && active_si_depth.is_none()
                        && sst_depth.is_some()
                        && local.as_ref() == b"si"
                    {
                        strings.push(String::new());
                    }
                }
                pop_ns_decls(&mut ns_stack, empty_depth);
            }
            Ok(Event::Text(e)) => {
                if in_t_depth.is_some() && !is_alt_skipping(&alt_stack) && skip_rph_depth.is_none()
                {
                    let decoded = e.decode().map_err(|err| xml_err(part, err.to_string()))?;
                    active_si_text.push_str(&decoded);
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if in_t_depth.is_some() && !is_alt_skipping(&alt_stack) && skip_rph_depth.is_none()
                {
                    let decoded = decode_general_ref(&e).map_err(|msg| xml_err(part, msg))?;
                    active_si_text.push_str(&decoded);
                }
            }
            Ok(Event::CData(e)) => {
                if in_t_depth.is_some() && !is_alt_skipping(&alt_stack) && skip_rph_depth.is_none()
                {
                    let decoded = e.decode().map_err(|err| xml_err(part, err.to_string()))?;
                    active_si_text.push_str(&decoded);
                }
            }
            Ok(Event::End(_)) => {
                let was_alt_skipping = handle_alt_content_end(depth, &mut alt_stack);
                if !was_alt_skipping && !is_alt_skipping(&alt_stack) {
                    if skip_rph_depth == Some(depth) {
                        skip_rph_depth = None;
                    }
                    if in_t_depth == Some(depth) {
                        in_t_depth = None;
                    }
                    if active_si_depth == Some(depth) {
                        strings.push(std::mem::take(&mut active_si_text));
                        active_si_depth = None;
                    }
                    if sst_depth == Some(depth) {
                        sst_depth = None;
                    }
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

    if depth != 0 {
        return Err(xml_err(part, "truncated XML: unclosed element before EOF"));
    }

    Ok(strings)
}
