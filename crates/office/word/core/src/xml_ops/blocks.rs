//! WordprocessingML table (`<w:tbl>`), opaque block (`<w:sdt>`, bookmarks), and
//! `<mc:AlternateContent>` parsing helpers.

use opc_core::XmlFragment;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::error::WordError;
use crate::lexical::LexicalTextRun;
use crate::schema::{KIND_RAW_OPAQUE, KIND_TABLE};
use crate::types::{BlockId, MC_NS};
use crate::xml_ops::body::ParsedBodyBlock;
use crate::xml_ops::{
    NsScope, decode_general_ref, is_wml_ns, pop_ns_decls, push_ns_decls, resolve_element_ns,
    xml_err,
};

pub(crate) struct AltContentFrame {
    pub depth: usize,
    pub saw_choice: bool,
    pub skip_depth: Option<usize>,
}

pub(crate) fn is_alt_skipping(alt_stack: &[AltContentFrame]) -> bool {
    alt_stack.iter().any(|f| f.skip_depth.is_some())
}

pub(crate) fn is_skipped_wml_subtree(local: &[u8]) -> bool {
    matches!(
        local,
        b"del" | b"moveFrom" | b"pPrChange" | b"rPrChange" | b"tblPrChange" | b"txbxContent"
    )
}

pub(crate) fn handle_alt_content_start(
    e: &BytesStart<'_>,
    depth: usize,
    ns_stack: &[NsScope],
    alt_stack: &mut Vec<AltContentFrame>,
    part: &str,
) -> Result<bool, WordError> {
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
) -> Result<bool, WordError> {
    if is_alt_skipping(alt_stack) {
        return Ok(false);
    }
    if resolve_element_ns(e, ns_stack, part)? == Some(MC_NS)
        && let Some(frame) = alt_stack.last_mut()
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

pub(crate) fn parse_table_block(
    block_id: BlockId,
    raw_xml: &str,
    leading_trivia: String,
    base_ns: &[NsScope],
    part: &str,
) -> Result<ParsedBodyBlock, WordError> {
    let mut reader = Reader::from_str(raw_xml);
    reader.config_mut().trim_text(false);

    let mut depth: usize = 0;
    let mut ns_stack = base_ns.to_vec();
    let mut alt_stack: Vec<AltContentFrame> = Vec::new();
    let mut skip_wml_depth: Option<usize> = None;

    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut active_row: Option<(usize, Vec<String>)> = None;
    let mut active_cell: Option<(usize, Vec<String>)> = None;
    let mut active_para: Option<(usize, String)> = None;
    let mut active_run_depth: Option<usize> = None;
    let mut in_text_depth: Option<usize> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                push_ns_decls(&e, depth, &mut ns_stack, part)?;
                if skip_wml_depth.is_some() {
                    continue;
                }
                if handle_alt_content_start(&e, depth, &ns_stack, &mut alt_stack, part)? {
                    continue;
                }
                if is_alt_skipping(&alt_stack) {
                    continue;
                }

                let local = e.local_name();
                let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;
                if !is_wml_ns(elem_ns) {
                    continue;
                }
                if is_skipped_wml_subtree(local.as_ref()) {
                    skip_wml_depth = Some(depth);
                    continue;
                }

                match local.as_ref() {
                    b"tr" if depth == 2 && active_row.is_none() => {
                        active_row = Some((depth, Vec::new()));
                    }
                    b"tc" if active_row.as_ref().is_some_and(|(rd, _)| depth == rd + 1) => {
                        active_cell = Some((depth, Vec::new()));
                    }
                    b"p" if active_cell.is_some() && active_para.is_none() => {
                        active_para = Some((depth, String::new()));
                    }
                    b"r" if active_para.is_some() && active_run_depth.is_none() => {
                        active_run_depth = Some(depth);
                    }
                    b"t" if active_run_depth.is_some_and(|rd| depth == rd + 1) => {
                        in_text_depth = Some(depth);
                    }
                    b"br" | b"cr" if active_run_depth.is_some_and(|rd| depth == rd + 1) => {
                        if let Some((_, text)) = active_para.as_mut() {
                            text.push('\n');
                        }
                    }
                    b"tab" if active_run_depth.is_some_and(|rd| depth == rd + 1) => {
                        if let Some((_, text)) = active_para.as_mut() {
                            text.push('\t');
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let empty_depth = depth + 1;
                push_ns_decls(&e, empty_depth, &mut ns_stack, part)?;
                if skip_wml_depth.is_some() {
                    pop_ns_decls(&mut ns_stack, empty_depth);
                    continue;
                }
                if handle_alt_content_empty(&e, depth, &ns_stack, &mut alt_stack, part)? {
                    pop_ns_decls(&mut ns_stack, empty_depth);
                    continue;
                }
                if !is_alt_skipping(&alt_stack) {
                    let local = e.local_name();
                    let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;
                    if is_wml_ns(elem_ns)
                        && active_run_depth == Some(depth)
                        && let Some((_, text)) = active_para.as_mut()
                    {
                        match local.as_ref() {
                            b"br" | b"cr" => text.push('\n'),
                            b"tab" => text.push('\t'),
                            _ => {}
                        }
                    }
                }
                pop_ns_decls(&mut ns_stack, empty_depth);
            }
            Ok(Event::Text(e)) => {
                if skip_wml_depth.is_none()
                    && !is_alt_skipping(&alt_stack)
                    && in_text_depth.is_some()
                    && let Some((_, text)) = active_para.as_mut()
                {
                    let decoded = e.decode().map_err(|err| xml_err(part, err.to_string()))?;
                    text.push_str(&decoded);
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if skip_wml_depth.is_none()
                    && !is_alt_skipping(&alt_stack)
                    && in_text_depth.is_some()
                    && let Some((_, text)) = active_para.as_mut()
                {
                    let decoded = decode_general_ref(&e).map_err(|msg| xml_err(part, msg))?;
                    text.push_str(&decoded);
                }
            }
            Ok(Event::CData(e)) => {
                if skip_wml_depth.is_none()
                    && !is_alt_skipping(&alt_stack)
                    && in_text_depth.is_some()
                    && let Some((_, text)) = active_para.as_mut()
                {
                    let decoded = e.decode().map_err(|err| xml_err(part, err.to_string()))?;
                    text.push_str(&decoded);
                }
            }
            Ok(Event::End(_)) => {
                let was_wml_skipping = if skip_wml_depth == Some(depth) {
                    skip_wml_depth = None;
                    true
                } else {
                    skip_wml_depth.is_some()
                };
                let was_alt_skipping = if !was_wml_skipping {
                    handle_alt_content_end(depth, &mut alt_stack)
                } else {
                    false
                };
                if !was_wml_skipping && !was_alt_skipping && !is_alt_skipping(&alt_stack) {
                    if in_text_depth == Some(depth) {
                        in_text_depth = None;
                    }
                    if active_run_depth == Some(depth) {
                        active_run_depth = None;
                    }
                    if active_para.as_ref().is_some_and(|(d, _)| *d == depth) {
                        let (_, para_text) = active_para.take().expect("active_para set");
                        if let Some((_, cell_paras)) = active_cell.as_mut() {
                            cell_paras.push(para_text);
                        }
                    }
                    if active_cell.as_ref().is_some_and(|(d, _)| *d == depth) {
                        let (_, cell_paras) = active_cell.take().expect("active_cell set");
                        if let Some((_, row_cells)) = active_row.as_mut() {
                            row_cells.push(cell_paras.join("\n"));
                        }
                    }
                    if active_row.as_ref().is_some_and(|(d, _)| *d == depth) {
                        let (_, row_cells) = active_row.take().expect("active_row set");
                        rows.push(row_cells);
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

    Ok(ParsedBodyBlock {
        block_id,
        kind: KIND_TABLE.to_owned(),
        heading_level: None,
        list_ordered: false,
        list_indent: 0,
        list_marker: String::new(),
        code_language: None,
        table_rows: rows,
        image_part_path: None,
        image_alt: String::new(),
        opaque_tag: String::new(),
        runs: Vec::new(),
        raw_xml: XmlFragment::new(raw_xml),
        leading_trivia,
        p_pr_template: None,
        r_pr_template: None,
    })
}

pub(crate) fn parse_opaque_block(
    block_id: BlockId,
    qname: &str,
    raw_xml: &str,
    leading_trivia: String,
    base_ns: &[NsScope],
    part: &str,
) -> Result<ParsedBodyBlock, WordError> {
    let mut reader = Reader::from_str(raw_xml);
    reader.config_mut().trim_text(false);

    let mut depth: usize = 0;
    let mut ns_stack = base_ns.to_vec();
    let mut alt_stack: Vec<AltContentFrame> = Vec::new();
    let mut skip_wml_depth: Option<usize> = None;
    let mut in_text_depth: Option<usize> = None;
    let mut paragraphs: Vec<String> = Vec::new();
    let mut current_para: Option<(usize, String)> = None;
    let mut loose_text = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                push_ns_decls(&e, depth, &mut ns_stack, part)?;
                if skip_wml_depth.is_some() {
                    continue;
                }
                if handle_alt_content_start(&e, depth, &ns_stack, &mut alt_stack, part)? {
                    continue;
                }
                if is_alt_skipping(&alt_stack) {
                    continue;
                }
                let local = e.local_name();
                let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;
                if is_wml_ns(elem_ns) {
                    if is_skipped_wml_subtree(local.as_ref()) {
                        skip_wml_depth = Some(depth);
                        continue;
                    }
                    match local.as_ref() {
                        b"p" if current_para.is_none() => {
                            current_para = Some((depth, String::new()));
                        }
                        b"t" => {
                            in_text_depth = Some(depth);
                        }
                        b"br" | b"cr" => {
                            if let Some((_, ref mut p)) = current_para {
                                p.push('\n');
                            } else {
                                loose_text.push('\n');
                            }
                        }
                        b"tab" => {
                            if let Some((_, ref mut p)) = current_para {
                                p.push('\t');
                            } else {
                                loose_text.push('\t');
                            }
                        }
                        _ => {}
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                let empty_depth = depth + 1;
                push_ns_decls(&e, empty_depth, &mut ns_stack, part)?;
                if skip_wml_depth.is_none()
                    && !handle_alt_content_empty(&e, depth, &ns_stack, &mut alt_stack, part)?
                    && !is_alt_skipping(&alt_stack)
                {
                    let local = e.local_name();
                    let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;
                    if is_wml_ns(elem_ns) {
                        match local.as_ref() {
                            b"br" | b"cr" => {
                                if let Some((_, ref mut p)) = current_para {
                                    p.push('\n');
                                } else {
                                    loose_text.push('\n');
                                }
                            }
                            b"tab" => {
                                if let Some((_, ref mut p)) = current_para {
                                    p.push('\t');
                                } else {
                                    loose_text.push('\t');
                                }
                            }
                            _ => {}
                        }
                    }
                }
                pop_ns_decls(&mut ns_stack, empty_depth);
            }
            Ok(Event::Text(e)) => {
                if skip_wml_depth.is_none()
                    && !is_alt_skipping(&alt_stack)
                    && in_text_depth.is_some()
                {
                    let decoded = e.decode().map_err(|err| xml_err(part, err.to_string()))?;
                    if let Some((_, ref mut p)) = current_para {
                        p.push_str(&decoded);
                    } else {
                        loose_text.push_str(&decoded);
                    }
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if skip_wml_depth.is_none()
                    && !is_alt_skipping(&alt_stack)
                    && in_text_depth.is_some()
                {
                    let decoded = decode_general_ref(&e).map_err(|msg| xml_err(part, msg))?;
                    if let Some((_, ref mut p)) = current_para {
                        p.push_str(&decoded);
                    } else {
                        loose_text.push_str(&decoded);
                    }
                }
            }
            Ok(Event::CData(e)) => {
                if skip_wml_depth.is_none()
                    && !is_alt_skipping(&alt_stack)
                    && in_text_depth.is_some()
                {
                    let decoded = e.decode().map_err(|err| xml_err(part, err.to_string()))?;
                    if let Some((_, ref mut p)) = current_para {
                        p.push_str(&decoded);
                    } else {
                        loose_text.push_str(&decoded);
                    }
                }
            }
            Ok(Event::End(_)) => {
                let was_wml_skipping = if skip_wml_depth == Some(depth) {
                    skip_wml_depth = None;
                    true
                } else {
                    skip_wml_depth.is_some()
                };
                let was_alt_skipping = if !was_wml_skipping {
                    handle_alt_content_end(depth, &mut alt_stack)
                } else {
                    false
                };
                if !was_wml_skipping && !was_alt_skipping && !is_alt_skipping(&alt_stack) {
                    if in_text_depth == Some(depth) {
                        in_text_depth = None;
                    }
                    if current_para.as_ref().is_some_and(|(d, _)| *d == depth) {
                        let (_, text) = current_para.take().expect("current_para set");
                        if !text.is_empty() {
                            paragraphs.push(text);
                        }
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

    let plain_text = if !paragraphs.is_empty() {
        paragraphs.join("\n")
    } else {
        loose_text
    };
    let runs = if plain_text.is_empty() {
        Vec::new()
    } else {
        vec![LexicalTextRun::plain(plain_text)]
    };

    Ok(ParsedBodyBlock {
        block_id,
        kind: KIND_RAW_OPAQUE.to_owned(),
        heading_level: None,
        list_ordered: false,
        list_indent: 0,
        list_marker: String::new(),
        code_language: None,
        table_rows: Vec::new(),
        image_part_path: None,
        image_alt: String::new(),
        opaque_tag: qname.to_owned(),
        runs,
        raw_xml: XmlFragment::new(raw_xml),
        leading_trivia,
        p_pr_template: None,
        r_pr_template: None,
    })
}
