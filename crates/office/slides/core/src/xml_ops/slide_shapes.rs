//! Slide `<p:sp>` / `<p:txBody>` byte-span parser, serializer, and surgical splicer.

use std::collections::HashSet;

use opc_core::XmlFragment;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use serde::{Deserialize, Serialize};

use crate::error::SlidesError;
use crate::types::{DML_NS, DML_NS_STRICT, MC_NS, PML_NS, PML_NS_STRICT, ShapeId};
use crate::xml_ops::{
    NsScope, attr_value, decode_general_ref, element_qname, find_prefix_for_uris, pop_ns_decls,
    push_ns_decls, qualified, resolve_element_ns, strip_bom, xml_err,
};

/// Captured formatting fragments for a single DrawingML `<a:p>` paragraph.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParagraphTemplate {
    /// Original `<a:pPr .../>` or `<a:pPr>...</a:pPr>` raw XML fragment, if present.
    pub p_pr: Option<String>,
    /// Original first run's `<a:rPr .../>` or `<a:rPr>...</a:rPr>` raw XML fragment, if present.
    pub r_pr: Option<String>,
    /// Original `<a:endParaRPr .../>` or `<a:endParaRPr>...</a:endParaRPr>` raw XML fragment.
    pub end_para_r_pr: Option<String>,
}

/// Parsed shape text body located inside a PresentationML slide XML part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedShapeText {
    /// Validated unique shape identifier on this slide.
    pub shape_id: ShapeId,
    /// Shape display name from `p:cNvPr/@name` (may be empty).
    pub name: String,
    /// Qualified tag name of the text body element (for example `"p:txBody"`).
    pub body_tag: String,
    /// Exact opening tag with attributes (for example `"<p:txBody>"`).
    pub body_open_tag: String,
    /// Exact original `<a:bodyPr>` and `<a:lstStyle>` prefix inside `<p:txBody>`.
    pub body_head: String,
    /// DrawingML namespace prefix active in scope at `<p:txBody>` (normally `"a"`).
    pub dml_prefix: String,
    /// Exact original `<p:txBody>...</p:txBody>` (or `<p:txBody/>`) XML slice.
    pub raw_tx_body: XmlFragment,
    /// Exact `(start, end)` UTF-8 byte offsets of `raw_tx_body` in the source slide XML.
    pub tx_body_span: (usize, usize),
    /// Decoded plain-text paragraphs inside `<p:txBody>` (one entry per `<a:p>`).
    pub paragraphs: Vec<String>,
    /// Per-paragraph formatting templates preserved for re-serialization on edit.
    pub para_templates: Vec<ParagraphTemplate>,
}

struct AltContentFrame {
    depth: usize,
    saw_choice: bool,
    skip_depth: Option<usize>,
}

struct ActiveShape {
    depth: usize,
    raw_id: Option<String>,
    name: String,
    in_nv_sp_pr: bool,
    tx_body: Option<FinishedTxBody>,
    active_tx_body: Option<ActiveTxBody>,
}

struct FinishedTxBody {
    body_tag: String,
    body_open_tag: String,
    body_head: String,
    dml_prefix: String,
    span: (usize, usize),
    paragraphs: Vec<String>,
    para_templates: Vec<ParagraphTemplate>,
}

struct ActiveTxBody {
    depth: usize,
    start: usize,
    body_tag: String,
    body_open_tag: String,
    body_head: String,
    dml_prefix: String,
    head_child: Option<(usize, usize)>,
    seen_paragraph: bool,
    paragraphs: Vec<String>,
    para_templates: Vec<ParagraphTemplate>,
    active_para: Option<ActiveParagraph>,
}

struct ActiveParagraph {
    depth: usize,
    text: String,
    template: ParagraphTemplate,
    capture_fragment: Option<(FragmentSlot, usize, usize)>,
    in_run_or_field_depth: Option<usize>,
    in_text_depth: Option<usize>,
}

#[derive(Clone, Copy)]
enum FragmentSlot {
    Paragraph,
    Run,
    EndParagraph,
}

fn is_pml_ns(ns: Option<&str>) -> bool {
    matches!(ns, Some(PML_NS) | Some(PML_NS_STRICT))
}

fn resolve_tx_body_dml_binding(ns_stack: &[NsScope], raw_open_tag: &str) -> (String, String) {
    match find_prefix_for_uris(ns_stack, &[DML_NS, DML_NS_STRICT]) {
        Some(Some(prefix)) => (prefix.to_owned(), raw_open_tag.to_owned()),
        Some(None) => (String::new(), raw_open_tag.to_owned()),
        None => {
            // DrawingML is not bound in scope on `<p:txBody>` or its ancestors; inject an
            // explicit `xmlns:a` declaration onto the re-serialized opening tag.
            let injected = match raw_open_tag.strip_suffix('>') {
                Some(head) => format!(r#"{head} xmlns:a="{DML_NS}">"#),
                None => raw_open_tag.to_owned(),
            };
            ("a".to_owned(), injected)
        }
    }
}

/// Parses every PresentationML `<p:sp>` text body (`<p:txBody>`) inside `<p:spTree>` on a
/// slide with exact byte spans, skipping `<mc:Fallback>` branches when `<mc:Choice>` is present.
pub fn parse_slide_shapes(
    slide_xml: &str,
    part: &str,
) -> Result<Vec<ParsedShapeText>, SlidesError> {
    let (bom_len, body) = strip_bom(slide_xml);
    let mut reader = Reader::from_str(body);
    reader.config_mut().trim_text(false);

    let mut depth: usize = 0;
    let mut ns_stack: Vec<NsScope> = Vec::new();
    let mut alt_stack: Vec<AltContentFrame> = Vec::new();
    let mut sp_tree_depth: Option<usize> = None;
    let mut active_shape: Option<ActiveShape> = None;
    let mut shapes = Vec::new();
    let mut seen_ids = HashSet::new();
    let mut shape_counter: usize = 0;

    loop {
        let ev_start = bom_len + reader.buffer_position() as usize;
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let ev_end = bom_len + reader.buffer_position() as usize;
                depth += 1;
                push_ns_decls(&e, depth, &mut ns_stack, part)?;

                if alt_stack.iter().any(|f| f.skip_depth.is_some()) {
                    continue;
                }

                let local = e.local_name();
                let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;

                if elem_ns == Some(MC_NS) {
                    if local.as_ref() == b"AlternateContent" {
                        alt_stack.push(AltContentFrame {
                            depth,
                            saw_choice: false,
                            skip_depth: None,
                        });
                        continue;
                    }
                    if let Some(frame) = alt_stack.last_mut()
                        && depth == frame.depth + 1
                    {
                        match local.as_ref() {
                            b"Choice" => {
                                frame.saw_choice = true;
                                continue;
                            }
                            b"Fallback" => {
                                if frame.saw_choice {
                                    frame.skip_depth = Some(depth);
                                }
                                continue;
                            }
                            _ => {}
                        }
                    }
                }

                if sp_tree_depth.is_none() && local.as_ref() == b"spTree" && is_pml_ns(elem_ns) {
                    sp_tree_depth = Some(depth);
                    continue;
                }

                if active_shape.is_none()
                    && sp_tree_depth.is_some()
                    && local.as_ref() == b"sp"
                    && is_pml_ns(elem_ns)
                {
                    active_shape = Some(ActiveShape {
                        depth,
                        raw_id: None,
                        name: String::new(),
                        in_nv_sp_pr: false,
                        tx_body: None,
                        active_tx_body: None,
                    });
                    continue;
                }

                let Some(shape) = active_shape.as_mut() else {
                    continue;
                };

                if depth == shape.depth + 1 {
                    match local.as_ref() {
                        b"nvSpPr" => shape.in_nv_sp_pr = true,
                        b"txBody" if shape.tx_body.is_none() && shape.active_tx_body.is_none() => {
                            let body_tag = element_qname(&e, part)?;
                            let (dml_prefix, body_open_tag) = resolve_tx_body_dml_binding(
                                &ns_stack,
                                &slide_xml[ev_start..ev_end],
                            );
                            shape.active_tx_body = Some(ActiveTxBody {
                                depth,
                                start: ev_start,
                                body_tag,
                                body_open_tag,
                                body_head: String::new(),
                                dml_prefix,
                                head_child: None,
                                seen_paragraph: false,
                                paragraphs: Vec::new(),
                                para_templates: Vec::new(),
                                active_para: None,
                            });
                        }
                        _ => {}
                    }
                    continue;
                }

                if shape.in_nv_sp_pr && depth == shape.depth + 2 && local.as_ref() == b"cNvPr" {
                    extract_cnv_pr(&e, part, &mut shape.raw_id, &mut shape.name)?;
                    continue;
                }

                if let Some(tx) = shape.active_tx_body.as_mut() {
                    handle_tx_body_start(tx, &e, depth, ev_start);
                }
            }
            Ok(Event::Empty(e)) => {
                let ev_end = bom_len + reader.buffer_position() as usize;
                if alt_stack.iter().any(|f| f.skip_depth.is_some()) {
                    continue;
                }

                let empty_depth = depth + 1;
                push_ns_decls(&e, empty_depth, &mut ns_stack, part)?;
                let local = e.local_name();
                let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;

                if elem_ns == Some(MC_NS)
                    && let Some(frame) = alt_stack.last_mut()
                    && depth == frame.depth
                    && local.as_ref() == b"Choice"
                {
                    frame.saw_choice = true;
                    pop_ns_decls(&mut ns_stack, empty_depth);
                    continue;
                }

                let res = (|| -> Result<(), SlidesError> {
                    let Some(shape) = active_shape.as_mut() else {
                        return Ok(());
                    };

                    if shape.in_nv_sp_pr && depth == shape.depth + 1 && local.as_ref() == b"cNvPr" {
                        extract_cnv_pr(&e, part, &mut shape.raw_id, &mut shape.name)?;
                        return Ok(());
                    }

                    if depth == shape.depth
                        && local.as_ref() == b"txBody"
                        && shape.tx_body.is_none()
                        && shape.active_tx_body.is_none()
                    {
                        let body_tag = element_qname(&e, part)?;
                        let raw_empty = &slide_xml[ev_start..ev_end];
                        let open_base = raw_empty
                            .strip_suffix("/>")
                            .map_or_else(|| format!("<{body_tag}>"), |s| format!("{s}>"));
                        let (dml_prefix, body_open_tag) =
                            resolve_tx_body_dml_binding(&ns_stack, &open_base);
                        shape.tx_body = Some(FinishedTxBody {
                            body_tag,
                            body_open_tag,
                            body_head: String::new(),
                            dml_prefix,
                            span: (ev_start, ev_end),
                            paragraphs: Vec::new(),
                            para_templates: Vec::new(),
                        });
                        return Ok(());
                    }

                    if let Some(tx) = shape.active_tx_body.as_mut() {
                        handle_tx_body_empty(tx, &e, depth, ev_start, ev_end, slide_xml);
                    }
                    Ok(())
                })();

                pop_ns_decls(&mut ns_stack, empty_depth);
                res?;
            }
            Ok(Event::Text(e)) => {
                if !alt_stack.iter().any(|f| f.skip_depth.is_some())
                    && let Some(para) = active_text_para(&mut active_shape)
                {
                    let decoded = e.decode().map_err(|err| xml_err(part, err.to_string()))?;
                    para.text.push_str(&decoded);
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if !alt_stack.iter().any(|f| f.skip_depth.is_some())
                    && let Some(para) = active_text_para(&mut active_shape)
                {
                    let decoded = decode_general_ref(&e).map_err(|msg| xml_err(part, msg))?;
                    para.text.push_str(&decoded);
                }
            }
            Ok(Event::CData(e)) => {
                if !alt_stack.iter().any(|f| f.skip_depth.is_some())
                    && let Some(para) = active_text_para(&mut active_shape)
                {
                    let decoded = e.decode().map_err(|err| xml_err(part, err.to_string()))?;
                    para.text.push_str(&decoded);
                }
            }
            Ok(Event::End(_)) => {
                let ev_end = bom_len + reader.buffer_position() as usize;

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

                if !was_skipping && !alt_stack.iter().any(|f| f.skip_depth.is_some()) {
                    let mut finished_shape = false;

                    if let Some(shape) = active_shape.as_mut() {
                        if let Some(tx) = shape.active_tx_body.as_mut() {
                            if let Some(para) = tx.active_para.as_mut() {
                                if let Some((slot, start, cap_depth)) = para.capture_fragment
                                    && depth == cap_depth
                                {
                                    assign_fragment(
                                        &mut para.template,
                                        slot,
                                        &slide_xml[start..ev_end],
                                    );
                                    para.capture_fragment = None;
                                }
                                if para.in_text_depth == Some(depth) {
                                    para.in_text_depth = None;
                                }
                                if para.in_run_or_field_depth == Some(depth) {
                                    para.in_run_or_field_depth = None;
                                }
                                if depth == para.depth {
                                    let finished_para =
                                        tx.active_para.take().expect("active_para set");
                                    tx.paragraphs.push(finished_para.text);
                                    tx.para_templates.push(finished_para.template);
                                }
                            } else if let Some((start, head_depth)) = tx.head_child
                                && depth == head_depth
                            {
                                tx.body_head.push_str(&slide_xml[start..ev_end]);
                                tx.head_child = None;
                            }

                            if depth == tx.depth {
                                let finished_tx =
                                    shape.active_tx_body.take().expect("active_tx_body set");
                                shape.tx_body = Some(FinishedTxBody {
                                    body_tag: finished_tx.body_tag,
                                    body_open_tag: finished_tx.body_open_tag,
                                    body_head: finished_tx.body_head,
                                    dml_prefix: finished_tx.dml_prefix,
                                    span: (finished_tx.start, ev_end),
                                    paragraphs: finished_tx.paragraphs,
                                    para_templates: finished_tx.para_templates,
                                });
                            }
                        } else if shape.in_nv_sp_pr && depth == shape.depth + 1 {
                            shape.in_nv_sp_pr = false;
                        }

                        if depth == shape.depth {
                            finished_shape = true;
                        }
                    }

                    if finished_shape {
                        let shape = active_shape.take().expect("active_shape set");
                        if let Some(tx) = shape.tx_body {
                            shape_counter += 1;
                            let base_id = shape
                                .raw_id
                                .filter(|s| !s.is_empty() && ShapeId::parse(s).is_ok())
                                .unwrap_or_else(|| format!("sp{shape_counter}"));
                            let mut unique_id = base_id.clone();
                            let mut dup_idx: u32 = 2;
                            while !seen_ids.insert(unique_id.clone()) {
                                unique_id = format!("{base_id}~{dup_idx}");
                                dup_idx += 1;
                            }
                            let raw_tx_body = XmlFragment::new(&slide_xml[tx.span.0..tx.span.1]);
                            shapes.push(ParsedShapeText {
                                shape_id: ShapeId::parse(&unique_id)?,
                                name: shape.name,
                                body_tag: tx.body_tag,
                                body_open_tag: tx.body_open_tag,
                                body_head: tx.body_head,
                                dml_prefix: tx.dml_prefix,
                                raw_tx_body,
                                tx_body_span: tx.span,
                                paragraphs: tx.paragraphs,
                                para_templates: tx.para_templates,
                            });
                        }
                    }

                    if sp_tree_depth == Some(depth) {
                        sp_tree_depth = None;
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

    Ok(shapes)
}

fn active_text_para(active_shape: &mut Option<ActiveShape>) -> Option<&mut ActiveParagraph> {
    let para = active_shape
        .as_mut()?
        .active_tx_body
        .as_mut()?
        .active_para
        .as_mut()?;
    para.in_text_depth.map(|_| para)
}

fn extract_cnv_pr(
    e: &BytesStart<'_>,
    part: &str,
    raw_id: &mut Option<String>,
    name: &mut String,
) -> Result<(), SlidesError> {
    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|err| xml_err(part, err.to_string()))?;
        match attr.key.local_name().as_ref() {
            b"id" if attr.key.prefix().is_none() => {
                *raw_id = Some(attr_value(&attr, part)?);
            }
            b"name" if attr.key.prefix().is_none() => {
                *name = attr_value(&attr, part)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn handle_tx_body_start(tx: &mut ActiveTxBody, e: &BytesStart<'_>, depth: usize, ev_start: usize) {
    let local = e.local_name();
    if depth == tx.depth + 1 {
        match local.as_ref() {
            b"bodyPr" | b"lstStyle" if !tx.seen_paragraph => {
                tx.head_child = Some((ev_start, depth));
            }
            b"p" => {
                tx.seen_paragraph = true;
                tx.active_para = Some(ActiveParagraph {
                    depth,
                    text: String::new(),
                    template: ParagraphTemplate::default(),
                    capture_fragment: None,
                    in_run_or_field_depth: None,
                    in_text_depth: None,
                });
            }
            _ => {}
        }
        return;
    }

    let Some(para) = tx.active_para.as_mut() else {
        return;
    };
    if para.capture_fragment.is_some() {
        return;
    }

    if depth == para.depth + 1 {
        match local.as_ref() {
            b"pPr" => {
                para.capture_fragment = Some((FragmentSlot::Paragraph, ev_start, depth));
            }
            b"endParaRPr" => {
                para.capture_fragment = Some((FragmentSlot::EndParagraph, ev_start, depth));
            }
            b"r" | b"fld" => {
                para.in_run_or_field_depth = Some(depth);
            }
            b"br" => {
                para.text.push('\n');
            }
            _ => {}
        }
    } else if para
        .in_run_or_field_depth
        .is_some_and(|run_depth| depth == run_depth + 1)
    {
        match local.as_ref() {
            b"rPr" if para.template.r_pr.is_none() => {
                para.capture_fragment = Some((FragmentSlot::Run, ev_start, depth));
            }
            b"t" => {
                para.in_text_depth = Some(depth);
            }
            _ => {}
        }
    }
}

fn handle_tx_body_empty(
    tx: &mut ActiveTxBody,
    e: &BytesStart<'_>,
    depth: usize,
    ev_start: usize,
    ev_end: usize,
    slide_xml: &str,
) {
    let local = e.local_name();
    if depth == tx.depth {
        match local.as_ref() {
            b"bodyPr" | b"lstStyle" if !tx.seen_paragraph => {
                tx.body_head.push_str(&slide_xml[ev_start..ev_end]);
            }
            b"p" => {
                tx.seen_paragraph = true;
                tx.paragraphs.push(String::new());
                tx.para_templates.push(ParagraphTemplate::default());
            }
            _ => {}
        }
        return;
    }

    let Some(para) = tx.active_para.as_mut() else {
        return;
    };
    if para.capture_fragment.is_some() {
        return;
    }

    if depth == para.depth {
        match local.as_ref() {
            b"pPr" => assign_fragment(
                &mut para.template,
                FragmentSlot::Paragraph,
                &slide_xml[ev_start..ev_end],
            ),
            b"endParaRPr" => assign_fragment(
                &mut para.template,
                FragmentSlot::EndParagraph,
                &slide_xml[ev_start..ev_end],
            ),
            b"br" => para.text.push('\n'),
            _ => {}
        }
    } else if para.in_run_or_field_depth == Some(depth)
        && local.as_ref() == b"rPr"
        && para.template.r_pr.is_none()
    {
        assign_fragment(
            &mut para.template,
            FragmentSlot::Run,
            &slide_xml[ev_start..ev_end],
        );
    }
}

fn assign_fragment(template: &mut ParagraphTemplate, slot: FragmentSlot, raw: &str) {
    match slot {
        FragmentSlot::Paragraph => template.p_pr = Some(raw.to_owned()),
        FragmentSlot::Run => template.r_pr = Some(raw.to_owned()),
        FragmentSlot::EndParagraph => template.end_para_r_pr = Some(raw.to_owned()),
    }
}

fn has_body_pr(body_head: &str) -> bool {
    let mut reader = Reader::from_str(body_head);
    reader.config_mut().trim_text(false);
    loop {
        match reader.read_event() {
            Ok(Event::Start(e) | Event::Empty(e)) => {
                if e.local_name().as_ref() == b"bodyPr" {
                    return true;
                }
            }
            Ok(Event::Eof) | Err(_) => return false,
            _ => {}
        }
    }
}

/// Serializes an edited shape text body (`<p:txBody>`) from its current paragraphs and
/// captured formatting templates.
///
/// Guarantees a mandatory `<{dml}:bodyPr/>` child (ECMA-376 Part 1 §21.1.2.1.40) and at least
/// one `<{dml}:p>` paragraph element.
pub fn serialize_tx_body(
    body_tag: &str,
    body_open_tag: &str,
    body_head: &str,
    dml_prefix: &str,
    paragraphs: &[String],
    templates: &[ParagraphTemplate],
) -> XmlFragment {
    let body_pr_tag = qualified(dml_prefix, "bodyPr");
    let p_tag = qualified(dml_prefix, "p");
    let r_tag = qualified(dml_prefix, "r");
    let t_tag = qualified(dml_prefix, "t");
    let br_tag = qualified(dml_prefix, "br");

    let mut out =
        String::with_capacity(body_open_tag.len() + body_head.len() + paragraphs.len() * 64 + 48);
    out.push_str(body_open_tag);
    if !has_body_pr(body_head) {
        out.push('<');
        out.push_str(&body_pr_tag);
        out.push_str("/>");
    }
    out.push_str(body_head);

    if paragraphs.is_empty() {
        out.push('<');
        out.push_str(&p_tag);
        out.push_str("/>");
    } else {
        for (idx, text) in paragraphs.iter().enumerate() {
            let tpl = templates.get(idx).or_else(|| templates.last());
            let p_pr = tpl.and_then(|t| t.p_pr.as_deref());
            let r_pr = tpl.and_then(|t| t.r_pr.as_deref());
            let end_pr = tpl.and_then(|t| t.end_para_r_pr.as_deref());

            if text.is_empty() && p_pr.is_none() && end_pr.is_none() {
                out.push('<');
                out.push_str(&p_tag);
                out.push_str("/>");
                continue;
            }

            out.push('<');
            out.push_str(&p_tag);
            out.push('>');
            if let Some(p_pr_xml) = p_pr {
                out.push_str(p_pr_xml);
            }
            if !text.is_empty() {
                let mut lines = text.split('\n').peekable();
                while let Some(line) = lines.next() {
                    if !line.is_empty() {
                        out.push('<');
                        out.push_str(&r_tag);
                        out.push('>');
                        if let Some(r_pr_xml) = r_pr {
                            out.push_str(r_pr_xml);
                        }
                        out.push('<');
                        out.push_str(&t_tag);
                        out.push('>');
                        escape_xml_text(&mut out, line);
                        out.push_str("</");
                        out.push_str(&t_tag);
                        out.push_str("></");
                        out.push_str(&r_tag);
                        out.push('>');
                    }
                    if lines.peek().is_some() {
                        if let Some(r_pr_xml) = r_pr {
                            out.push('<');
                            out.push_str(&br_tag);
                            out.push('>');
                            out.push_str(r_pr_xml);
                            out.push_str("</");
                            out.push_str(&br_tag);
                            out.push('>');
                        } else {
                            out.push('<');
                            out.push_str(&br_tag);
                            out.push_str("/>");
                        }
                    }
                }
            }
            if let Some(end_pr_xml) = end_pr {
                out.push_str(end_pr_xml);
            }
            out.push_str("</");
            out.push_str(&p_tag);
            out.push('>');
        }
    }

    out.push_str("</");
    out.push_str(body_tag);
    out.push('>');
    XmlFragment::new(out)
}

/// Splices non-overlapping byte-span replacements into `raw_slide_xml`, leaving every byte
/// outside those spans byte-for-byte identical.
pub fn splice_tx_bodies(raw_slide_xml: &str, replacements: &[(usize, usize, String)]) -> String {
    if replacements.is_empty() {
        return raw_slide_xml.to_owned();
    }
    let mut sorted: Vec<&(usize, usize, String)> = replacements.iter().collect();
    sorted.sort_by_key(|(start, _, _)| *start);

    let mut out = String::with_capacity(raw_slide_xml.len());
    let mut cursor: usize = 0;
    for (start, end, replacement) in sorted {
        debug_assert!(*start >= cursor && *end >= *start && *end <= raw_slide_xml.len());
        out.push_str(&raw_slide_xml[cursor..*start]);
        out.push_str(replacement);
        cursor = *end;
    }
    out.push_str(&raw_slide_xml[cursor..]);
    out
}

/// Returns `true` if `ch` is permitted in XML 1.0 character data (W3C XML 1.0 §2.2).
fn is_valid_xml_1_0_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x09 | 0x0A | 0x0D | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF
    )
}

fn escape_xml_text(out: &mut String, text: &str) {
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
