//! Surgical WordprocessingML block serializer for dirty and newly inserted CRDT blocks.

use opc_core::{RelId, XmlFragment};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::lexical::LexicalTextRun;
use crate::schema::{
    BlockSnapshot, KIND_CODE_BLOCK, KIND_HEADING, KIND_HORIZONTAL_RULE, KIND_IMAGE, KIND_LIST_ITEM,
    KIND_PARAGRAPH, KIND_QUOTE, KIND_RAW_OPAQUE, KIND_TABLE,
};
use crate::types::{HeadingLevel, REL_NS, REL_NS_STRICT, TextFormatMask};
use crate::xml_ops::{StylesIndex, escape_xml_attr, escape_xml_text, infer_style_role, qualified};

/// Document- and block-level context passed to [`serialize_block_xml`].
pub(crate) struct SerializeCtx<'a> {
    pub wml_prefix: &'a str,
    pub rel_prefix: &'a str,
    pub strict_ooxml: bool,
    pub styles: Option<&'a StylesIndex>,
    pub p_pr_template: Option<&'a str>,
    pub r_pr_template: Option<&'a str>,
}

/// Serializes a dirty or newly inserted [`BlockSnapshot`] into valid WordprocessingML XML.
///
/// `alloc_hyperlink_rel` is called for any run carrying `link_url: Some(url)` to obtain an
/// external `RelId` registered in `document.xml.rels`.
pub(crate) fn serialize_block_xml<F>(
    block: &BlockSnapshot,
    ctx: &SerializeCtx<'_>,
    mut alloc_hyperlink_rel: F,
) -> XmlFragment
where
    F: FnMut(&str) -> RelId,
{
    let wml_prefix = ctx.wml_prefix;
    let p_tag = qualified(wml_prefix, "p");
    let p_pr_tag = qualified(wml_prefix, "pPr");
    let val_attr = qualified(wml_prefix, "val");

    match block.kind.as_str() {
        KIND_HORIZONTAL_RULE => {
            let p_bdr_tag = qualified(wml_prefix, "pBdr");
            let bottom_tag = qualified(wml_prefix, "bottom");
            let sz_attr = qualified(wml_prefix, "sz");
            let space_attr = qualified(wml_prefix, "space");
            let color_attr = qualified(wml_prefix, "color");
            XmlFragment::new(format!(
                "<{p_tag}><{p_pr_tag}><{p_bdr_tag}><{bottom_tag} {val_attr}=\"single\" \
                 {sz_attr}=\"6\" {space_attr}=\"1\" {color_attr}=\"auto\"/></{p_bdr_tag}></{p_pr_tag}></{p_tag}>"
            ))
        }
        KIND_TABLE => serialize_table_xml(&block.table_rows, wml_prefix),
        KIND_PARAGRAPH | KIND_HEADING | KIND_LIST_ITEM | KIND_QUOTE | KIND_CODE_BLOCK => {
            let mut out = String::new();
            out.push('<');
            out.push_str(&p_tag);
            out.push('>');

            let p_pr_xml = build_p_pr_xml(block, ctx);
            if !p_pr_xml.is_empty() {
                out.push_str(&p_pr_xml);
            }

            let neutral_r_pr = ctx
                .r_pr_template
                .and_then(|tpl| strip_lexical_format_from_r_pr(tpl, false));
            let neutral_r_pr_no_fonts = ctx
                .r_pr_template
                .and_then(|tpl| strip_lexical_format_from_r_pr(tpl, true));

            if block.kind == KIND_CODE_BLOCK {
                let code_runs = if block.runs.is_empty() && !block.plain_text.is_empty() {
                    vec![LexicalTextRun::formatted(
                        block.plain_text.clone(),
                        TextFormatMask::CODE,
                    )]
                } else {
                    block.runs.clone()
                };
                for run in &code_runs {
                    let base_r_pr = if run.format.contains(TextFormatMask::CODE) {
                        neutral_r_pr_no_fonts.as_deref()
                    } else {
                        neutral_r_pr.as_deref()
                    };
                    serialize_run_xml(&mut out, run, ctx, base_r_pr, &mut alloc_hyperlink_rel);
                }
            } else {
                for run in &block.runs {
                    let base_r_pr = if run.format.contains(TextFormatMask::CODE) {
                        neutral_r_pr_no_fonts.as_deref()
                    } else {
                        neutral_r_pr.as_deref()
                    };
                    serialize_run_xml(&mut out, run, ctx, base_r_pr, &mut alloc_hyperlink_rel);
                }
            }

            out.push_str("</");
            out.push_str(&p_tag);
            out.push('>');
            XmlFragment::new(out)
        }
        KIND_IMAGE | KIND_RAW_OPAQUE => {
            if block.plain_text.is_empty() {
                XmlFragment::new(format!("<{p_tag}/>"))
            } else {
                let mut out = format!("<{p_tag}>");
                serialize_run_xml(
                    &mut out,
                    &LexicalTextRun::plain(block.plain_text.clone()),
                    ctx,
                    None,
                    &mut alloc_hyperlink_rel,
                );
                out.push_str(&format!("</{p_tag}>"));
                XmlFragment::new(out)
            }
        }
        _ => XmlFragment::new(format!("<{p_tag}/>")),
    }
}

fn build_p_pr_xml(block: &BlockSnapshot, ctx: &SerializeCtx<'_>) -> String {
    let wml_prefix = ctx.wml_prefix;
    let p_pr_tag = qualified(wml_prefix, "pPr");
    let p_style_tag = qualified(wml_prefix, "pStyle");
    let val_attr = qualified(wml_prefix, "val");

    let desired_style: Option<&str> = match block.kind.as_str() {
        KIND_HEADING => Some(
            block
                .heading_level
                .unwrap_or(HeadingLevel::H1)
                .wml_style_id(),
        ),
        KIND_QUOTE => Some("Quote"),
        KIND_CODE_BLOCK => Some("Code"),
        _ => None,
    };

    if let Some(tpl) = ctx.p_pr_template {
        match block.kind.as_str() {
            KIND_HEADING => {
                if let Some(style) = desired_style {
                    let without_num = strip_child_element_in_p_pr(tpl, b"numPr");
                    return upsert_p_style_in_p_pr(&without_num, wml_prefix, Some(style));
                }
            }
            KIND_PARAGRAPH => {
                // Demoting a heading (including custom styles.xml headings), list item, quote,
                // or code block to a plain paragraph strips both numPr and semantic pStyle.
                let without_num = strip_child_element_in_p_pr(tpl, b"numPr");
                return strip_semantic_p_style_in_p_pr(&without_num, ctx.styles);
            }
            _ => return tpl.to_owned(),
        }
    }

    match block.kind.as_str() {
        KIND_HEADING | KIND_QUOTE | KIND_CODE_BLOCK => {
            if let Some(style) = desired_style {
                format!("<{p_pr_tag}><{p_style_tag} {val_attr}=\"{style}\"/></{p_pr_tag}>")
            } else {
                String::new()
            }
        }
        KIND_LIST_ITEM => {
            let num_pr_tag = qualified(wml_prefix, "numPr");
            let ilvl_tag = qualified(wml_prefix, "ilvl");
            let num_id_tag = qualified(wml_prefix, "numId");
            let num_id = if block.list_ordered { "2" } else { "1" };
            format!(
                "<{p_pr_tag}><{num_pr_tag}><{ilvl_tag} {val_attr}=\"{}\"/>\
                 <{num_id_tag} {val_attr}=\"{num_id}\"/></{num_pr_tag}></{p_pr_tag}>",
                block.list_indent
            )
        }
        _ => String::new(),
    }
}

fn upsert_p_style_in_p_pr(p_pr: &str, wml_prefix: &str, new_style: Option<&str>) -> String {
    let p_style_tag = qualified(wml_prefix, "pStyle");
    let val_attr = qualified(wml_prefix, "val");
    let style_el = new_style
        .map(|s| format!("<{p_style_tag} {val_attr}=\"{s}\"/>"))
        .unwrap_or_default();

    let mut reader = Reader::from_str(p_pr);
    reader.config_mut().trim_text(false);
    let mut depth: usize = 0;
    let mut open_end: Option<usize> = None;
    let mut existing_span: Option<(usize, usize)> = None;
    let mut active_start: Option<usize> = None;

    loop {
        let ev_start = reader.buffer_position() as usize;
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let ev_end = reader.buffer_position() as usize;
                depth += 1;
                if depth == 1 {
                    open_end = Some(ev_end);
                } else if depth == 2 && e.local_name().as_ref() == b"pStyle" {
                    active_start = Some(ev_start);
                }
            }
            Ok(Event::Empty(e)) => {
                let ev_end = reader.buffer_position() as usize;
                if depth == 0 {
                    if style_el.is_empty() {
                        return p_pr.to_owned();
                    }
                    let name = e.name();
                    let qname = std::str::from_utf8(name.as_ref()).unwrap_or("w:pPr");
                    let head = p_pr.strip_suffix("/>").unwrap_or(p_pr);
                    return format!("{head}>{style_el}</{qname}>");
                }
                if depth == 1 && e.local_name().as_ref() == b"pStyle" {
                    existing_span = Some((ev_start, ev_end));
                }
            }
            Ok(Event::End(_)) => {
                let ev_end = reader.buffer_position() as usize;
                if depth == 2
                    && let Some(start) = active_start.take()
                {
                    existing_span = Some((start, ev_end));
                }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    if let Some((start, end)) = existing_span {
        format!("{}{style_el}{}", &p_pr[..start], &p_pr[end..])
    } else if let Some(pos) = open_end {
        format!("{}{style_el}{}", &p_pr[..pos], &p_pr[pos..])
    } else {
        p_pr.to_owned()
    }
}

fn strip_child_element_in_p_pr(p_pr: &str, local_target: &[u8]) -> String {
    let mut reader = Reader::from_str(p_pr);
    reader.config_mut().trim_text(false);
    let mut depth: usize = 0;
    let mut span: Option<(usize, usize)> = None;
    let mut active_start: Option<usize> = None;

    loop {
        let ev_start = reader.buffer_position() as usize;
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                if depth == 2 && e.local_name().as_ref() == local_target {
                    active_start = Some(ev_start);
                }
            }
            Ok(Event::Empty(e)) => {
                let ev_end = reader.buffer_position() as usize;
                if depth == 1 && e.local_name().as_ref() == local_target {
                    span = Some((ev_start, ev_end));
                }
            }
            Ok(Event::End(_)) => {
                let ev_end = reader.buffer_position() as usize;
                if depth == 2
                    && let Some(start) = active_start.take()
                {
                    span = Some((start, ev_end));
                }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    match span {
        Some((start, end)) => format!("{}{}", &p_pr[..start], &p_pr[end..]),
        None => p_pr.to_owned(),
    }
}

fn strip_semantic_p_style_in_p_pr(p_pr: &str, styles: Option<&StylesIndex>) -> String {
    let mut reader = Reader::from_str(p_pr);
    reader.config_mut().trim_text(false);
    let mut depth: usize = 0;
    let mut semantic_span: Option<(usize, usize)> = None;
    let mut active_start: Option<usize> = None;

    loop {
        let ev_start = reader.buffer_position() as usize;
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                if depth == 2
                    && e.local_name().as_ref() == b"pStyle"
                    && p_style_attr_is_semantic(&e, styles)
                {
                    active_start = Some(ev_start);
                }
            }
            Ok(Event::Empty(e)) => {
                let ev_end = reader.buffer_position() as usize;
                if depth == 1
                    && e.local_name().as_ref() == b"pStyle"
                    && p_style_attr_is_semantic(&e, styles)
                {
                    semantic_span = Some((ev_start, ev_end));
                }
            }
            Ok(Event::End(_)) => {
                let ev_end = reader.buffer_position() as usize;
                if depth == 2
                    && let Some(start) = active_start.take()
                {
                    semantic_span = Some((start, ev_end));
                }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    match semantic_span {
        Some((start, end)) => format!("{}{}", &p_pr[..start], &p_pr[end..]),
        None => p_pr.to_owned(),
    }
}

fn p_style_attr_is_semantic(e: &BytesStart<'_>, styles: Option<&StylesIndex>) -> bool {
    for attr in e.attributes().flatten() {
        if attr.key.local_name().as_ref() == b"val"
            && let Ok(val) = attr.normalized_value(quick_xml::XmlVersion::Implicit1_0)
        {
            let resolved = styles
                .and_then(|idx| idx.resolve(&val))
                .or_else(|| infer_style_role(&val, None, None));
            if resolved.is_some() {
                return true;
            }
        }
    }
    false
}

/// Strips Lexical-managed inline formatting elements (`b`, `bCs`, `i`, `iCs`, `strike`, `dstrike`,
/// `u`, `vertAlign`, `rPrChange`, monospace `rFonts`, and code `rStyle`) from a captured
/// `<w:rPr>...</w:rPr>` template, returning only the neutral inner child XML (such as `sz`,
/// `color`, `lang`, or non-monospace `rFonts`). When `strip_all_r_fonts` is `true` (used when
/// emitting a `CODE` run that appends its own `<w:rFonts>`), all `<w:rFonts>` children are
/// stripped so `CT_RPr` keeps `maxOccurs="1"`.
fn strip_lexical_format_from_r_pr(r_pr: &str, strip_all_r_fonts: bool) -> Option<String> {
    let mut reader = Reader::from_str(r_pr);
    reader.config_mut().trim_text(false);
    let mut depth: usize = 0;
    let mut inner_out = String::new();
    let mut keep_start: Option<usize> = None;

    loop {
        let ev_start = reader.buffer_position() as usize;
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                if depth == 2 && !is_lexical_managed_r_pr_child(&e, strip_all_r_fonts) {
                    keep_start = Some(ev_start);
                }
            }
            Ok(Event::Empty(e)) => {
                let ev_end = reader.buffer_position() as usize;
                if depth == 1 && !is_lexical_managed_r_pr_child(&e, strip_all_r_fonts) {
                    inner_out.push_str(&r_pr[ev_start..ev_end]);
                }
            }
            Ok(Event::End(_)) => {
                let ev_end = reader.buffer_position() as usize;
                if depth == 2
                    && let Some(start) = keep_start.take()
                {
                    inner_out.push_str(&r_pr[start..ev_end]);
                }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    (!inner_out.is_empty()).then_some(inner_out)
}

fn is_lexical_managed_r_pr_child(e: &BytesStart<'_>, strip_all_r_fonts: bool) -> bool {
    match e.local_name().as_ref() {
        b"b" | b"bCs" | b"i" | b"iCs" | b"strike" | b"dstrike" | b"u" | b"vertAlign"
        | b"rPrChange" => true,
        b"rStyle" => e.attributes().flatten().any(|attr| {
            attr.key.local_name().as_ref() == b"val"
                && attr
                    .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                    .is_ok_and(|v| {
                        let low = v.to_ascii_lowercase();
                        low.contains("code") || low == "verbatimchar"
                    })
        }),
        b"rFonts" => {
            strip_all_r_fonts
                || e.attributes().flatten().any(|attr| {
                    matches!(attr.key.local_name().as_ref(), b"ascii" | b"hAnsi" | b"cs")
                        && attr
                            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                            .is_ok_and(|font| {
                                let low = font.to_ascii_lowercase();
                                low.contains("mono")
                                    || low.contains("courier")
                                    || low.contains("consolas")
                                    || low.contains("menlo")
                                    || low.contains("monaco")
                                    || low.contains("fira code")
                            })
                })
        }
        _ => false,
    }
}

fn serialize_run_xml<F>(
    out: &mut String,
    run: &LexicalTextRun,
    ctx: &SerializeCtx<'_>,
    neutral_r_pr_inner: Option<&str>,
    alloc_hyperlink_rel: &mut F,
) where
    F: FnMut(&str) -> RelId,
{
    if run.text.is_empty() {
        return;
    }

    let wml_prefix = ctx.wml_prefix;
    let rel_prefix = ctx.rel_prefix;
    let hyperlink_tag = qualified(wml_prefix, "hyperlink");
    let r_tag = qualified(wml_prefix, "r");
    let t_tag = qualified(wml_prefix, "t");
    let br_tag = qualified(wml_prefix, "br");
    let tab_tag = qualified(wml_prefix, "tab");

    let has_link = if let Some(ref url) = run.link_url {
        let rel_id = alloc_hyperlink_rel(url);
        out.push('<');
        out.push_str(&hyperlink_tag);
        if rel_prefix.is_empty() {
            let rel_uri = if ctx.strict_ooxml {
                REL_NS_STRICT
            } else {
                REL_NS
            };
            out.push_str(" xmlns:r=\"");
            out.push_str(rel_uri);
            out.push_str("\" r:id=\"");
        } else {
            out.push(' ');
            out.push_str(rel_prefix);
            out.push_str(":id=\"");
        }
        escape_xml_attr(out, rel_id.as_str());
        out.push_str("\">");
        true
    } else {
        false
    };

    out.push('<');
    out.push_str(&r_tag);
    out.push('>');

    if !run.format.is_empty() || neutral_r_pr_inner.is_some() {
        let r_pr_tag = qualified(wml_prefix, "rPr");
        out.push('<');
        out.push_str(&r_pr_tag);
        out.push('>');
        if let Some(neutral) = neutral_r_pr_inner {
            out.push_str(neutral);
        }
        if !run.format.is_empty() {
            serialize_r_pr_children_from_mask(out, run.format, wml_prefix);
        }
        out.push_str("</");
        out.push_str(&r_pr_tag);
        out.push('>');
    }

    let mut lines = run.text.split('\n').peekable();
    while let Some(line) = lines.next() {
        let mut tabs = line.split('\t').peekable();
        while let Some(segment) = tabs.next() {
            if !segment.is_empty() {
                out.push('<');
                out.push_str(&t_tag);
                out.push_str(" xml:space=\"preserve\">");
                escape_xml_text(out, segment);
                out.push_str("</");
                out.push_str(&t_tag);
                out.push('>');
            }
            if tabs.peek().is_some() {
                out.push('<');
                out.push_str(&tab_tag);
                out.push_str("/>");
            }
        }
        if lines.peek().is_some() {
            out.push('<');
            out.push_str(&br_tag);
            out.push_str("/>");
        }
    }

    out.push_str("</");
    out.push_str(&r_tag);
    out.push('>');

    if has_link {
        out.push_str("</");
        out.push_str(&hyperlink_tag);
        out.push('>');
    }
}

fn serialize_r_pr_children_from_mask(out: &mut String, mask: TextFormatMask, wml_prefix: &str) {
    let val_attr = qualified(wml_prefix, "val");
    if mask.contains(TextFormatMask::BOLD) {
        out.push('<');
        out.push_str(&qualified(wml_prefix, "b"));
        out.push_str("/>");
    }
    if mask.contains(TextFormatMask::ITALIC) {
        out.push('<');
        out.push_str(&qualified(wml_prefix, "i"));
        out.push_str("/>");
    }
    if mask.contains(TextFormatMask::STRIKETHROUGH) {
        out.push('<');
        out.push_str(&qualified(wml_prefix, "strike"));
        out.push_str("/>");
    }
    if mask.contains(TextFormatMask::UNDERLINE) {
        out.push('<');
        out.push_str(&qualified(wml_prefix, "u"));
        out.push(' ');
        out.push_str(&val_attr);
        out.push_str("=\"single\"/>");
    }
    if mask.contains(TextFormatMask::CODE) {
        let r_fonts = qualified(wml_prefix, "rFonts");
        let ascii = qualified(wml_prefix, "ascii");
        let h_ansi = qualified(wml_prefix, "hAnsi");
        out.push('<');
        out.push_str(&r_fonts);
        out.push(' ');
        out.push_str(&ascii);
        out.push_str("=\"Courier New\" ");
        out.push_str(&h_ansi);
        out.push_str("=\"Courier New\"/>");
    }
    if mask.contains(TextFormatMask::SUBSCRIPT) {
        out.push('<');
        out.push_str(&qualified(wml_prefix, "vertAlign"));
        out.push(' ');
        out.push_str(&val_attr);
        out.push_str("=\"subscript\"/>");
    } else if mask.contains(TextFormatMask::SUPERSCRIPT) {
        out.push('<');
        out.push_str(&qualified(wml_prefix, "vertAlign"));
        out.push(' ');
        out.push_str(&val_attr);
        out.push_str("=\"superscript\"/>");
    }
}

fn serialize_table_xml(rows: &[Vec<String>], wml_prefix: &str) -> XmlFragment {
    let tbl_tag = qualified(wml_prefix, "tbl");
    let tr_tag = qualified(wml_prefix, "tr");
    let tc_tag = qualified(wml_prefix, "tc");
    let p_tag = qualified(wml_prefix, "p");
    let r_tag = qualified(wml_prefix, "r");
    let t_tag = qualified(wml_prefix, "t");

    let mut out = format!("<{tbl_tag}>");
    for row in rows {
        out.push('<');
        out.push_str(&tr_tag);
        out.push('>');
        for cell in row {
            out.push('<');
            out.push_str(&tc_tag);
            out.push_str("><");
            out.push_str(&p_tag);
            out.push('>');
            if !cell.is_empty() {
                out.push('<');
                out.push_str(&r_tag);
                out.push_str("><");
                out.push_str(&t_tag);
                out.push_str(" xml:space=\"preserve\">");
                escape_xml_text(&mut out, cell);
                out.push_str("</");
                out.push_str(&t_tag);
                out.push_str("></");
                out.push_str(&r_tag);
                out.push('>');
            }
            out.push_str("</");
            out.push_str(&p_tag);
            out.push_str("></");
            out.push_str(&tc_tag);
            out.push('>');
        }
        out.push_str("</");
        out.push_str(&tr_tag);
        out.push('>');
    }
    out.push_str("</");
    out.push_str(&tbl_tag);
    out.push('>');
    XmlFragment::new(out)
}
