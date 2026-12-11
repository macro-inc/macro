//! WordprocessingML `<w:body>` and `<w:p>` byte-span parser.

use opc_core::{PartPath, RelId, RelationshipTarget, Relationships, XmlFragment};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::error::WordError;
use crate::lexical::LexicalTextRun;
use crate::schema::{
    KIND_CODE_BLOCK, KIND_HEADING, KIND_HORIZONTAL_RULE, KIND_IMAGE, KIND_LIST_ITEM,
    KIND_PARAGRAPH, KIND_QUOTE,
};
use crate::types::{
    BlockId, DML_NS, DML_NS_STRICT, HeadingLevel, REL_NS, REL_NS_STRICT, TextFormatMask, VML_NS,
    WML_NS, WML_NS_STRICT, WP_NS, WP_NS_STRICT,
};
use crate::xml_ops::blocks::{
    AltContentFrame, handle_alt_content_empty, handle_alt_content_end, handle_alt_content_start,
    is_alt_skipping, is_skipped_wml_subtree, parse_opaque_block, parse_table_block,
};
use crate::xml_ops::{
    NsScope, NumberingIndex, StyleRole, StylesIndex, attr_value, decode_general_ref, element_qname,
    find_prefix_for_uris, infer_style_role, is_wml_ns, pop_ns_decls, push_ns_decls, read_ns_attr,
    read_wml_attr, resolve_element_ns, snapshot_ns_at_depth_zero, strip_bom, xml_err,
};

/// A single top-level `<w:body>` block parsed with its exact raw XML bytes and formatting templates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedBodyBlock {
    /// Deterministic validated block identifier (`b1`, `b2`, ...).
    pub block_id: BlockId,
    /// Block kind constant (`KIND_PARAGRAPH`, `KIND_HEADING`, etc.).
    pub kind: String,
    /// Heading level when `kind == KIND_HEADING`.
    pub heading_level: Option<HeadingLevel>,
    /// Whether this block is an ordered list item.
    pub list_ordered: bool,
    /// Zero-based list nesting depth.
    pub list_indent: u8,
    /// Display list marker (`"-"` or `"1."`).
    pub list_marker: String,
    /// Optional code block language hint.
    pub code_language: Option<String>,
    /// Extracted table cell rows when `kind == KIND_TABLE`.
    pub table_rows: Vec<Vec<String>>,
    /// Resolved internal image part path when `kind == KIND_IMAGE`.
    pub image_part_path: Option<PartPath>,
    /// Image alt/description text when `kind == KIND_IMAGE`.
    pub image_alt: String,
    /// Qualified tag name when `kind == KIND_RAW_OPAQUE`.
    pub opaque_tag: String,
    /// Extracted inline text runs (for text-bearing blocks).
    pub runs: Vec<LexicalTextRun>,
    /// Exact original XML slice for per-block [`opc_core::RawGuard`] passthrough.
    pub raw_xml: XmlFragment,
    /// Exact whitespace/comment trivia immediately preceding this block in `<w:body>`.
    pub leading_trivia: String,
    /// Captured `<w:pPr>...</w:pPr>` fragment for surgical paragraph re-serialization.
    pub p_pr_template: Option<String>,
    /// Captured first run `<w:rPr>...</w:rPr>` fragment for surgical paragraph re-serialization.
    pub r_pr_template: Option<String>,
}

/// Parsed `<w:body>` shell and ordered top-level blocks from `/word/document.xml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedDocumentBody {
    /// Exact bytes from offset 0 of `document.xml` up to the first body block (or `</w:body>`).
    pub body_prefix: String,
    /// Exact bytes from end of last body block to EOF (including trailing `<w:sectPr>` and `</w:body>`).
    pub body_suffix: String,
    /// Active WordprocessingML XML namespace prefix in `<w:body>` (normally `"w"`).
    pub wml_prefix: String,
    /// Active OfficeDocument relationships prefix in `<w:body>` (normally `"r"`, or `""` if unbound).
    pub rel_prefix: String,
    /// `true` when the document uses ISO/IEC 29500 Strict OOXML namespaces.
    pub strict_ooxml: bool,
    /// Ordered top-level body blocks excluding any trailing `<w:sectPr>`.
    pub blocks: Vec<ParsedBodyBlock>,
}

struct RawBodyChild {
    start: usize,
    end: usize,
    local_name: Vec<u8>,
    is_wml: bool,
    qname: String,
}

struct BodyParseCtx<'a> {
    base_ns: &'a [NsScope],
    part: &'a str,
    rels: Option<&'a Relationships>,
    styles: Option<&'a StylesIndex>,
    numbering: Option<&'a NumberingIndex>,
}

/// Parses `/word/document.xml`'s `<w:body>` into its shell (`body_prefix` + `body_suffix`) and
/// ordered top-level [`ParsedBodyBlock`] items with exact raw XML slices.
pub fn parse_document_body(
    doc_xml: &str,
    part: &str,
    rels: Option<&Relationships>,
    styles: Option<&StylesIndex>,
    numbering: Option<&NumberingIndex>,
) -> Result<ParsedDocumentBody, WordError> {
    let (bom_len, body_str) = strip_bom(doc_xml);
    let mut reader = Reader::from_str(body_str);
    reader.config_mut().trim_text(false);

    let mut depth: usize = 0;
    let mut ns_stack: Vec<NsScope> = Vec::new();
    let mut body_depth: Option<usize> = None;
    let mut body_open_end: Option<usize> = None;
    let mut body_close_start: Option<usize> = None;
    let mut body_empty_span: Option<(usize, usize, String)> = None;
    let mut wml_prefix = "w".to_owned();
    let mut rel_prefix = String::new();
    let mut strict_ooxml = false;
    let mut body_ns_stack: Vec<NsScope> = Vec::new();

    let mut active_child: Option<(usize, usize, Vec<u8>, bool, String)> = None;
    let mut children: Vec<RawBodyChild> = Vec::new();

    loop {
        let ev_start = bom_len + reader.buffer_position() as usize;
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let ev_end = bom_len + reader.buffer_position() as usize;
                depth += 1;
                push_ns_decls(&e, depth, &mut ns_stack, part)?;
                let local = e.local_name();
                let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;

                if body_depth.is_none() && local.as_ref() == b"body" && is_wml_ns(elem_ns) {
                    body_depth = Some(depth);
                    body_open_end = Some(ev_end);
                    wml_prefix = resolve_wml_prefix(&ns_stack);
                    rel_prefix = resolve_rel_prefix(&ns_stack);
                    strict_ooxml = elem_ns == Some(WML_NS_STRICT);
                    body_ns_stack = snapshot_ns_at_depth_zero(&ns_stack);
                    continue;
                }

                if let Some(bd) = body_depth
                    && depth == bd + 1
                {
                    let qname = element_qname(&e, part)?;
                    active_child = Some((
                        depth,
                        ev_start,
                        local.as_ref().to_vec(),
                        is_wml_ns(elem_ns),
                        qname,
                    ));
                }
            }
            Ok(Event::Empty(e)) => {
                let ev_end = bom_len + reader.buffer_position() as usize;
                let empty_depth = depth + 1;
                push_ns_decls(&e, empty_depth, &mut ns_stack, part)?;
                let local = e.local_name();
                let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;

                if body_depth.is_none()
                    && body_empty_span.is_none()
                    && local.as_ref() == b"body"
                    && is_wml_ns(elem_ns)
                {
                    let qname = element_qname(&e, part)?;
                    wml_prefix = resolve_wml_prefix(&ns_stack);
                    rel_prefix = resolve_rel_prefix(&ns_stack);
                    strict_ooxml = elem_ns == Some(WML_NS_STRICT);
                    body_empty_span = Some((ev_start, ev_end, qname));
                } else if body_depth == Some(depth) {
                    let qname = element_qname(&e, part)?;
                    children.push(RawBodyChild {
                        start: ev_start,
                        end: ev_end,
                        local_name: local.as_ref().to_vec(),
                        is_wml: is_wml_ns(elem_ns),
                        qname,
                    });
                }

                pop_ns_decls(&mut ns_stack, empty_depth);
            }
            Ok(Event::End(_)) => {
                let ev_end = bom_len + reader.buffer_position() as usize;
                if let Some((cd, start, local_name, is_wml, qname)) = active_child.as_ref()
                    && *cd == depth
                {
                    children.push(RawBodyChild {
                        start: *start,
                        end: ev_end,
                        local_name: local_name.clone(),
                        is_wml: *is_wml,
                        qname: qname.clone(),
                    });
                    active_child = None;
                } else if body_depth == Some(depth) {
                    body_close_start = Some(ev_start);
                    body_depth = None;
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

    // Handle self-closing `<w:body/>`.
    if let Some((start, end, qname)) = body_empty_span {
        let raw_tag = &doc_xml[start..end];
        let open = raw_tag
            .strip_suffix("/>")
            .map_or_else(|| format!("<{qname}>"), |head| format!("{head}>"));
        let body_prefix = format!("{}{open}", &doc_xml[..start]);
        let body_suffix = format!("</{qname}>{}", &doc_xml[end..]);
        return Ok(ParsedDocumentBody {
            body_prefix,
            body_suffix,
            wml_prefix,
            rel_prefix,
            strict_ooxml,
            blocks: Vec::new(),
        });
    }

    let open_end =
        body_open_end.ok_or_else(|| xml_err(part, "missing WordprocessingML <w:body> element"))?;
    let close_start =
        body_close_start.ok_or_else(|| xml_err(part, "unclosed WordprocessingML <w:body>"))?;

    // If the final child element of `<w:body>` is `<w:sectPr>`, keep it inside `body_suffix`
    // so newly inserted paragraphs always land before the section properties.
    let trailing_sect_start = children
        .last()
        .filter(|child| child.is_wml && child.local_name.as_slice() == b"sectPr")
        .map(|child| child.start);
    if trailing_sect_start.is_some() {
        children.pop();
    }

    if children.is_empty() {
        let split_at = trailing_sect_start.unwrap_or(close_start);
        return Ok(ParsedDocumentBody {
            body_prefix: doc_xml[..split_at].to_owned(),
            body_suffix: doc_xml[split_at..].to_owned(),
            wml_prefix,
            rel_prefix,
            strict_ooxml,
            blocks: Vec::new(),
        });
    }

    let body_prefix = doc_xml[..open_end].to_owned();
    let suffix_start = children.last().map_or(close_start, |c| c.end);
    let body_suffix = doc_xml[suffix_start..].to_owned();

    let ctx = BodyParseCtx {
        base_ns: &body_ns_stack,
        part,
        rels,
        styles,
        numbering,
    };

    let mut blocks = Vec::with_capacity(children.len());
    let mut prev_end = open_end;

    for (idx, child) in children.iter().enumerate() {
        let block_id = BlockId::parse(&format!("b{}", idx + 1))?;
        let leading_trivia = doc_xml[prev_end..child.start].to_owned();
        let raw_slice = &doc_xml[child.start..child.end];
        prev_end = child.end;

        let parsed = if child.is_wml && child.local_name.as_slice() == b"p" {
            parse_paragraph_block(block_id, raw_slice, leading_trivia, &ctx)?
        } else if child.is_wml && child.local_name.as_slice() == b"tbl" {
            parse_table_block(block_id, raw_slice, leading_trivia, &body_ns_stack, part)?
        } else {
            parse_opaque_block(
                block_id,
                &child.qname,
                raw_slice,
                leading_trivia,
                &body_ns_stack,
                part,
            )?
        };
        blocks.push(parsed);
    }

    Ok(ParsedDocumentBody {
        body_prefix,
        body_suffix,
        wml_prefix,
        rel_prefix,
        strict_ooxml,
        blocks,
    })
}

fn resolve_wml_prefix(ns_stack: &[NsScope]) -> String {
    match find_prefix_for_uris(ns_stack, &[WML_NS, WML_NS_STRICT]) {
        Some(Some(pref)) => pref.to_owned(),
        Some(None) => String::new(),
        None => "w".to_owned(),
    }
}

fn resolve_rel_prefix(ns_stack: &[NsScope]) -> String {
    match find_prefix_for_uris(ns_stack, &[REL_NS, REL_NS_STRICT]) {
        Some(Some(pref)) => pref.to_owned(),
        _ => String::new(),
    }
}

fn parse_paragraph_block(
    block_id: BlockId,
    raw_xml: &str,
    leading_trivia: String,
    ctx: &BodyParseCtx<'_>,
) -> Result<ParsedBodyBlock, WordError> {
    let BodyParseCtx {
        base_ns,
        part,
        rels,
        styles,
        numbering,
    } = *ctx;
    let mut reader = Reader::from_str(raw_xml);
    reader.config_mut().trim_text(false);

    let mut depth: usize = 0;
    let mut ns_stack = base_ns.to_vec();
    let mut alt_stack: Vec<AltContentFrame> = Vec::new();
    let mut skip_wml_depth: Option<usize> = None;

    let mut p_pr_template: Option<String> = None;
    let mut p_pr_span_start: Option<(usize, usize)> = None;
    let mut p_style: Option<String> = None;
    let mut in_num_pr_depth: Option<usize> = None;
    let mut num_id: Option<String> = None;
    let mut num_ilvl: u8 = 0;
    let mut in_p_bdr_depth: Option<usize> = None;
    let mut has_bottom_border = false;

    let mut hyperlink_stack: Vec<(usize, Option<String>)> = Vec::new();
    let mut active_run_depth: Option<usize> = None;
    let mut active_run_format = TextFormatMask::NONE;
    let mut in_r_pr_depth: Option<usize> = None;
    let mut r_pr_template: Option<String> = None;
    let mut r_pr_span_start: Option<(usize, usize)> = None;
    let mut in_text_depth: Option<usize> = None;
    let mut active_run_text = String::new();
    let mut runs: Vec<LexicalTextRun> = Vec::new();

    let mut image_part_path: Option<PartPath> = None;
    let mut image_alt = String::new();

    loop {
        let ev_start = reader.buffer_position() as usize;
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
                        b"pPr" if depth == 2 && p_pr_template.is_none() => {
                            p_pr_span_start = Some((ev_start, depth));
                        }
                        b"pStyle" if p_pr_span_start.is_some_and(|(_, d)| depth == d + 1) => {
                            p_style = read_wml_attr(&e, b"val", &ns_stack, part)?;
                        }
                        b"numPr" if p_pr_span_start.is_some_and(|(_, d)| depth == d + 1) => {
                            in_num_pr_depth = Some(depth);
                        }
                        b"pBdr" if p_pr_span_start.is_some_and(|(_, d)| depth == d + 1) => {
                            in_p_bdr_depth = Some(depth);
                        }
                        b"hyperlink" if p_pr_span_start.is_none() => {
                            let url = resolve_hyperlink_url(&e, &ns_stack, rels, part)?;
                            hyperlink_stack.push((depth, url));
                        }
                        b"r" if p_pr_span_start.is_none() && active_run_depth.is_none() => {
                            active_run_depth = Some(depth);
                            active_run_format = TextFormatMask::NONE;
                            active_run_text.clear();
                        }
                        b"rPr"
                            if active_run_depth.is_some_and(|rd| depth == rd + 1)
                                && in_r_pr_depth.is_none() =>
                        {
                            in_r_pr_depth = Some(depth);
                            if r_pr_template.is_none() {
                                r_pr_span_start = Some((ev_start, depth));
                            }
                        }
                        b"t" if active_run_depth.is_some_and(|rd| depth == rd + 1) => {
                            in_text_depth = Some(depth);
                        }
                        b"br" | b"cr" if active_run_depth.is_some_and(|rd| depth == rd + 1) => {
                            active_run_text.push('\n');
                        }
                        b"tab" if active_run_depth.is_some_and(|rd| depth == rd + 1) => {
                            active_run_text.push('\t');
                        }
                        _ if in_r_pr_depth.is_some_and(|d| depth == d + 1) => {
                            apply_r_pr_element(&e, &ns_stack, part, &mut active_run_format)?;
                        }
                        _ if in_num_pr_depth.is_some_and(|d| depth == d + 1) => {
                            inspect_num_pr_child(&e, &ns_stack, part, &mut num_id, &mut num_ilvl)?;
                        }
                        _ if in_p_bdr_depth.is_some_and(|d| depth == d + 1)
                            && local.as_ref() == b"bottom" =>
                        {
                            if is_visible_border(&e, &ns_stack, part)? {
                                has_bottom_border = true;
                            }
                        }
                        _ => {}
                    }
                } else {
                    inspect_media_element(
                        &e,
                        elem_ns,
                        &ns_stack,
                        rels,
                        part,
                        &mut image_part_path,
                        &mut image_alt,
                    )?;
                }
            }
            Ok(Event::Empty(e)) => {
                let ev_end = reader.buffer_position() as usize;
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
                if is_alt_skipping(&alt_stack) {
                    pop_ns_decls(&mut ns_stack, empty_depth);
                    continue;
                }

                let local = e.local_name();
                let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;
                if is_wml_ns(elem_ns) {
                    if !is_skipped_wml_subtree(local.as_ref()) {
                        match local.as_ref() {
                            b"pPr" if depth == 1 && p_pr_template.is_none() => {
                                p_pr_template = Some(raw_xml[ev_start..ev_end].to_owned());
                            }
                            b"pStyle" if p_pr_span_start.is_some_and(|(_, d)| depth == d) => {
                                p_style = read_wml_attr(&e, b"val", &ns_stack, part)?;
                            }
                            b"rPr"
                                if active_run_depth == Some(depth) && r_pr_template.is_none() =>
                            {
                                r_pr_template = Some(raw_xml[ev_start..ev_end].to_owned());
                            }
                            b"br" | b"cr" if active_run_depth == Some(depth) => {
                                active_run_text.push('\n');
                            }
                            b"tab" if active_run_depth == Some(depth) => {
                                active_run_text.push('\t');
                            }
                            _ if in_r_pr_depth == Some(depth) => {
                                apply_r_pr_element(&e, &ns_stack, part, &mut active_run_format)?;
                            }
                            _ if in_num_pr_depth == Some(depth) => {
                                inspect_num_pr_child(
                                    &e,
                                    &ns_stack,
                                    part,
                                    &mut num_id,
                                    &mut num_ilvl,
                                )?;
                            }
                            _ if in_p_bdr_depth == Some(depth) && local.as_ref() == b"bottom" => {
                                if is_visible_border(&e, &ns_stack, part)? {
                                    has_bottom_border = true;
                                }
                            }
                            _ => {}
                        }
                    }
                } else {
                    inspect_media_element(
                        &e,
                        elem_ns,
                        &ns_stack,
                        rels,
                        part,
                        &mut image_part_path,
                        &mut image_alt,
                    )?;
                }

                pop_ns_decls(&mut ns_stack, empty_depth);
            }
            Ok(Event::Text(e)) => {
                if skip_wml_depth.is_none()
                    && !is_alt_skipping(&alt_stack)
                    && in_text_depth.is_some()
                {
                    let decoded = e.decode().map_err(|err| xml_err(part, err.to_string()))?;
                    active_run_text.push_str(&decoded);
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if skip_wml_depth.is_none()
                    && !is_alt_skipping(&alt_stack)
                    && in_text_depth.is_some()
                {
                    let decoded = decode_general_ref(&e).map_err(|msg| xml_err(part, msg))?;
                    active_run_text.push_str(&decoded);
                }
            }
            Ok(Event::CData(e)) => {
                if skip_wml_depth.is_none()
                    && !is_alt_skipping(&alt_stack)
                    && in_text_depth.is_some()
                {
                    let decoded = e.decode().map_err(|err| xml_err(part, err.to_string()))?;
                    active_run_text.push_str(&decoded);
                }
            }
            Ok(Event::End(_)) => {
                let ev_end = reader.buffer_position() as usize;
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
                    if let Some((start, cap_depth)) = r_pr_span_start
                        && cap_depth == depth
                    {
                        r_pr_template = Some(raw_xml[start..ev_end].to_owned());
                        r_pr_span_start = None;
                    }
                    if in_r_pr_depth == Some(depth) {
                        in_r_pr_depth = None;
                    }
                    if active_run_depth == Some(depth) {
                        if !active_run_text.is_empty() {
                            let link_url = hyperlink_stack
                                .iter()
                                .rev()
                                .find_map(|(_, url)| url.clone());
                            push_coalesced_run(
                                &mut runs,
                                LexicalTextRun {
                                    text: std::mem::take(&mut active_run_text),
                                    format: active_run_format,
                                    link_url,
                                },
                            );
                        }
                        active_run_depth = None;
                        active_run_format = TextFormatMask::NONE;
                    }
                    if hyperlink_stack.last().is_some_and(|(d, _)| *d == depth) {
                        hyperlink_stack.pop();
                    }
                    if in_num_pr_depth == Some(depth) {
                        in_num_pr_depth = None;
                    }
                    if in_p_bdr_depth == Some(depth) {
                        in_p_bdr_depth = None;
                    }
                    if let Some((start, cap_depth)) = p_pr_span_start
                        && cap_depth == depth
                    {
                        p_pr_template = Some(raw_xml[start..ev_end].to_owned());
                        p_pr_span_start = None;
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

    let plain_is_empty = runs.iter().all(|r| r.text.trim().is_empty());
    let style_role = p_style.as_deref().and_then(|sid| {
        styles
            .and_then(|idx| idx.resolve(sid))
            .or_else(|| infer_style_role(sid, None, None))
    });

    let mut kind = KIND_PARAGRAPH.to_owned();
    let mut heading_level = None;
    let mut list_ordered = false;
    let mut list_indent = 0u8;
    let mut list_marker = String::new();

    if image_part_path.is_some() && plain_is_empty {
        kind = KIND_IMAGE.to_owned();
        runs.clear();
    } else if has_bottom_border && plain_is_empty {
        kind = KIND_HORIZONTAL_RULE.to_owned();
        runs.clear();
    } else if let Some(role) = style_role {
        match role {
            StyleRole::Heading(level) => {
                kind = KIND_HEADING.to_owned();
                heading_level = Some(level);
            }
            StyleRole::Quote => {
                kind = KIND_QUOTE.to_owned();
            }
            StyleRole::CodeBlock => {
                kind = KIND_CODE_BLOCK.to_owned();
            }
        }
    } else if let Some(ref nid) = num_id
        && nid != "0"
    {
        kind = KIND_LIST_ITEM.to_owned();
        list_indent = num_ilvl;
        let (ord, marker) =
            numbering.map_or_else(|| (false, "-".to_owned()), |idx| idx.resolve(nid, num_ilvl));
        list_ordered = ord;
        list_marker = marker;
    }

    Ok(ParsedBodyBlock {
        block_id,
        kind,
        heading_level,
        list_ordered,
        list_indent,
        list_marker,
        code_language: None,
        table_rows: Vec::new(),
        image_part_path,
        image_alt,
        opaque_tag: String::new(),
        runs,
        raw_xml: XmlFragment::new(raw_xml),
        leading_trivia,
        p_pr_template,
        r_pr_template,
    })
}

fn resolve_hyperlink_url(
    e: &BytesStart<'_>,
    ns_stack: &[NsScope],
    rels: Option<&Relationships>,
    part: &str,
) -> Result<Option<String>, WordError> {
    let Some(rels) = rels else {
        return Ok(None);
    };
    let Some(rid_raw) = read_ns_attr(e, b"id", &[REL_NS, REL_NS_STRICT], ns_stack, part)? else {
        return Ok(None);
    };
    let Ok(rid) = RelId::parse(&rid_raw) else {
        return Ok(None);
    };
    Ok(rels.get(&rid).and_then(|rel| match &rel.target {
        RelationshipTarget::External(url) => Some(url.clone()),
        RelationshipTarget::Internal(_) => None,
    }))
}

fn inspect_media_element(
    e: &BytesStart<'_>,
    elem_ns: Option<&str>,
    ns_stack: &[NsScope],
    rels: Option<&Relationships>,
    part: &str,
    image_part_path: &mut Option<PartPath>,
    image_alt: &mut String,
) -> Result<(), WordError> {
    let local = e.local_name();
    if matches!(elem_ns, Some(WP_NS) | Some(WP_NS_STRICT)) && local.as_ref() == b"docPr" {
        let mut descr: Option<String> = None;
        let mut name: Option<String> = None;
        for attr_res in e.attributes() {
            let attr = attr_res.map_err(|err| xml_err(part, err.to_string()))?;
            if attr.key.prefix().is_none() {
                match attr.key.local_name().as_ref() {
                    b"descr" => descr = Some(attr_value(&attr, part)?),
                    b"name" => name = Some(attr_value(&attr, part)?),
                    _ => {}
                }
            }
        }
        if image_alt.is_empty() {
            if let Some(d) = descr.filter(|s| !s.is_empty()) {
                *image_alt = d;
            } else if let Some(n) = name.filter(|s| !s.is_empty()) {
                *image_alt = n;
            }
        }
        return Ok(());
    }

    let rel_id_str =
        if matches!(elem_ns, Some(DML_NS) | Some(DML_NS_STRICT)) && local.as_ref() == b"blip" {
            read_ns_attr(e, b"embed", &[REL_NS, REL_NS_STRICT], ns_stack, part)?
        } else if elem_ns == Some(VML_NS) && local.as_ref() == b"imagedata" {
            read_ns_attr(e, b"id", &[REL_NS, REL_NS_STRICT], ns_stack, part)?
        } else {
            None
        };

    if image_part_path.is_none()
        && let Some(rid_raw) = rel_id_str
        && let Some(rels) = rels
        && let Ok(rid) = RelId::parse(&rid_raw)
        && let Ok(Some(target_path)) = rels.target_part(&rid)
    {
        *image_part_path = Some(target_path);
    }
    Ok(())
}

fn inspect_num_pr_child(
    e: &BytesStart<'_>,
    ns_stack: &[NsScope],
    part: &str,
    num_id: &mut Option<String>,
    num_ilvl: &mut u8,
) -> Result<(), WordError> {
    match e.local_name().as_ref() {
        b"numId" => {
            if let Some(val) = read_wml_attr(e, b"val", ns_stack, part)? {
                *num_id = Some(val);
            }
        }
        b"ilvl" => {
            if let Some(val) = read_wml_attr(e, b"val", ns_stack, part)?
                && let Ok(parsed) = val.parse::<u8>()
            {
                *num_ilvl = parsed;
            }
        }
        _ => {}
    }
    Ok(())
}

fn is_visible_border(
    e: &BytesStart<'_>,
    ns_stack: &[NsScope],
    part: &str,
) -> Result<bool, WordError> {
    let Some(val) = read_wml_attr(e, b"val", ns_stack, part)? else {
        return Ok(false);
    };
    Ok(!val.eq_ignore_ascii_case("none") && !val.eq_ignore_ascii_case("nil"))
}

fn is_wml_on(e: &BytesStart<'_>, ns_stack: &[NsScope], part: &str) -> Result<bool, WordError> {
    match read_wml_attr(e, b"val", ns_stack, part)? {
        None => Ok(true),
        Some(v) => Ok(!matches!(
            v.to_ascii_lowercase().as_str(),
            "0" | "false" | "off"
        )),
    }
}

fn apply_r_pr_element(
    e: &BytesStart<'_>,
    ns_stack: &[NsScope],
    part: &str,
    mask: &mut TextFormatMask,
) -> Result<(), WordError> {
    match e.local_name().as_ref() {
        b"b" | b"bCs" => {
            if is_wml_on(e, ns_stack, part)? {
                mask.insert(TextFormatMask::BOLD);
            } else {
                mask.remove(TextFormatMask::BOLD);
            }
        }
        b"i" | b"iCs" => {
            if is_wml_on(e, ns_stack, part)? {
                mask.insert(TextFormatMask::ITALIC);
            } else {
                mask.remove(TextFormatMask::ITALIC);
            }
        }
        b"strike" | b"dstrike" => {
            if is_wml_on(e, ns_stack, part)? {
                mask.insert(TextFormatMask::STRIKETHROUGH);
            } else {
                mask.remove(TextFormatMask::STRIKETHROUGH);
            }
        }
        b"u" => {
            let val = read_wml_attr(e, b"val", ns_stack, part)?;
            if val
                .as_deref()
                .is_none_or(|v| !v.eq_ignore_ascii_case("none"))
            {
                mask.insert(TextFormatMask::UNDERLINE);
            } else {
                mask.remove(TextFormatMask::UNDERLINE);
            }
        }
        b"vertAlign" => {
            if let Some(val) = read_wml_attr(e, b"val", ns_stack, part)? {
                match val.to_ascii_lowercase().as_str() {
                    "subscript" => mask.insert(TextFormatMask::SUBSCRIPT),
                    "superscript" => mask.insert(TextFormatMask::SUPERSCRIPT),
                    _ => {}
                }
            }
        }
        b"rStyle" => {
            if let Some(val) = read_wml_attr(e, b"val", ns_stack, part)? {
                let low = val.to_ascii_lowercase();
                if low.contains("code") || low == "verbatimchar" {
                    mask.insert(TextFormatMask::CODE);
                }
            }
        }
        b"rFonts" => {
            for attr_name in [b"ascii".as_slice(), b"hAnsi".as_slice(), b"cs".as_slice()] {
                if let Some(font) = read_wml_attr(e, attr_name, ns_stack, part)?
                    && is_monospace_font(&font)
                {
                    mask.insert(TextFormatMask::CODE);
                    break;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn is_monospace_font(font: &str) -> bool {
    let low = font.to_ascii_lowercase();
    low.contains("mono")
        || low.contains("courier")
        || low.contains("consolas")
        || low.contains("menlo")
        || low.contains("monaco")
        || low.contains("fira code")
}

fn push_coalesced_run(runs: &mut Vec<LexicalTextRun>, run: LexicalTextRun) {
    if let Some(last) = runs.last_mut()
        && last.format == run.format
        && last.link_url == run.link_url
    {
        last.text.push_str(&run.text);
    } else {
        runs.push(run);
    }
}
