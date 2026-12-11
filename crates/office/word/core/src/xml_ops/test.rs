use opc_core::{PartPath, RelId, RelSource, RelType, Relationships};

use super::{NumberingIndex, SerializeCtx, StylesIndex, parse_document_body, serialize_block_xml};
use crate::lexical::LexicalTextRun;
use crate::schema::{
    BlockSnapshot, KIND_HEADING, KIND_HORIZONTAL_RULE, KIND_IMAGE, KIND_LIST_ITEM, KIND_PARAGRAPH,
    KIND_RAW_OPAQUE, KIND_TABLE,
};
use crate::types::{
    BlockId, HeadingLevel, IMAGE_REL_TYPE, REL_NS_STRICT, TextFormatMask, WML_NS_STRICT,
};

#[test]
fn parses_body_skips_mc_fallback_and_preserves_trailing_sect_pr() {
    let xml = concat!(
        "\u{FEFF}",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006">"#,
        r#"<w:body>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Title</w:t></w:r></w:p>"#,
        r#"<w:p><mc:AlternateContent><mc:Choice Requires="wps"><w:r><w:t>Modern Choice</w:t></w:r></mc:Choice>"#,
        r#"<mc:Fallback><w:r><w:t>Stale Fallback</w:t></w:r></mc:Fallback></mc:AlternateContent></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:b/><w:i/><w:u w:val="single"/><w:strike/></w:rPr><w:t>Styled</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:b w:val="0"/><w:vertAlign w:val="superscript"/></w:rPr><w:t>2</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6"/></w:pBdr></w:pPr></w:p>"#,
        r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>A1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>B1</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        r#"<w:sdt><w:sdtContent><w:p><w:r><w:t>TOC Entry</w:t></w:r></w:p></w:sdtContent></w:sdt>"#,
        r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>"#,
        r#"</w:body></w:document>"#
    );

    let parsed = parse_document_body(xml, "/word/document.xml", None, None, None).expect("parse");
    assert_eq!(parsed.wml_prefix, "w");
    assert_eq!(parsed.rel_prefix, "r");
    assert!(parsed.body_suffix.starts_with("<w:sectPr>"));
    assert_eq!(parsed.blocks.len(), 7);

    assert_eq!(parsed.blocks[0].kind, KIND_HEADING);
    assert_eq!(parsed.blocks[0].heading_level, Some(HeadingLevel::H1));
    assert_eq!(parsed.blocks[0].runs[0].text, "Title");

    // mc:Fallback text must be skipped when mc:Choice is present.
    assert_eq!(parsed.blocks[1].kind, KIND_PARAGRAPH);
    assert_eq!(parsed.blocks[1].runs.len(), 1);
    assert_eq!(parsed.blocks[1].runs[0].text, "Modern Choice");

    // Run formatting bitmask: BOLD(1) | ITALIC(2) | STRIKE(4) | UNDERLINE(8) = 15.
    assert_eq!(parsed.blocks[2].runs[0].format.bits(), 15);
    // w:b w:val="0" clears bold, vertAlign="superscript" sets SUPERSCRIPT(64).
    assert_eq!(parsed.blocks[3].runs[0].format, TextFormatMask::SUPERSCRIPT);

    assert_eq!(parsed.blocks[4].kind, KIND_HORIZONTAL_RULE);
    assert_eq!(parsed.blocks[5].kind, KIND_TABLE);
    assert_eq!(parsed.blocks[5].table_rows, vec![vec!["A1", "B1"]]);
    assert_eq!(parsed.blocks[6].kind, KIND_RAW_OPAQUE);
    assert_eq!(parsed.blocks[6].opaque_tag, "w:sdt");
    assert_eq!(parsed.blocks[6].runs[0].text, "TOC Entry");
}

#[test]
fn resolves_styles_numbering_and_embedded_images_with_custom_namespace_prefixes() {
    let styles_xml = concat!(
        r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:style w:type="paragraph" w:styleId="CustomH3"><w:name w:val="Heading 3"/></w:style>"#,
        r#"</w:styles>"#
    );
    let numbering_xml = concat!(
        r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:abstractNum w:abstractNumId="10"><w:lvl w:ilvl="1"><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum>"#,
        r#"<w:num w:numId="42"><w:abstractNumId w:val="10"/></w:num>"#,
        r#"</w:numbering>"#
    );
    let styles = StylesIndex::parse(styles_xml, "/word/styles.xml").expect("styles");
    let numbering = NumberingIndex::parse(numbering_xml, "/word/numbering.xml").expect("numbering");

    let doc_path = PartPath::parse("/word/document.xml").expect("valid");
    let img_path = PartPath::parse("/word/media/pic.png").expect("valid");
    let mut rels = Relationships::empty(RelSource::Part(doc_path));
    rels.add_internal(
        RelType::parse(IMAGE_REL_TYPE).expect("valid"),
        &img_path,
        None,
    );

    let xml = concat!(
        r#"<wd:document xmlns:wd="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
        r#"xmlns:rel="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing">"#,
        r#"<wd:body>"#,
        r#"<wd:p><wd:pPr><wd:pStyle wd:val="CustomH3"/></wd:pPr><wd:r><wd:t>Custom</wd:t></wd:r></wd:p>"#,
        r#"<wd:p><wd:pPr><wd:numPr><wd:ilvl wd:val="1"/><wd:numId wd:val="42"/></wd:numPr></wd:pPr><wd:r><wd:t>Ordered</wd:t></wd:r></wd:p>"#,
        r#"<wd:p><wd:r><wd:drawing><wp:inline><wp:docPr id="1" name="Logo" descr="Company Logo"/><a:blip rel:embed="rId1"/></wp:inline></wd:drawing></wd:r></wd:p>"#,
        r#"</wd:body></wd:document>"#
    );

    let parsed = parse_document_body(
        xml,
        "/word/document.xml",
        Some(&rels),
        Some(&styles),
        Some(&numbering),
    )
    .expect("parse");
    assert_eq!(parsed.wml_prefix, "wd");
    assert_eq!(parsed.rel_prefix, "rel");
    assert_eq!(parsed.blocks[0].kind, KIND_HEADING);
    assert_eq!(parsed.blocks[0].heading_level, Some(HeadingLevel::H3));
    assert_eq!(parsed.blocks[1].kind, KIND_LIST_ITEM);
    assert!(parsed.blocks[1].list_ordered);
    assert_eq!(parsed.blocks[1].list_indent, 1);
    assert_eq!(parsed.blocks[2].kind, KIND_IMAGE);
    assert_eq!(parsed.blocks[2].image_part_path, Some(img_path));
    assert_eq!(parsed.blocks[2].image_alt, "Company Logo");
}

#[test]
fn serializer_strips_illegal_xml_1_0_control_chars_and_preserves_spaces() {
    let snapshot = BlockSnapshot {
        block_id: BlockId::parse("b1").expect("valid"),
        kind: KIND_PARAGRAPH.to_owned(),
        heading_level: None,
        list_ordered: false,
        list_indent: 0,
        list_marker: String::new(),
        code_language: None,
        table_rows: Vec::new(),
        image_part_path: None,
        image_alt: String::new(),
        opaque_tag: String::new(),
        runs: vec![LexicalTextRun::plain("  a\x00\x0B<&>b\tc\nd  ")],
        plain_text: "  a\x00\x0B<&>b\tc\nd  ".to_owned(),
    };

    let ctx = SerializeCtx {
        wml_prefix: "w",
        rel_prefix: "r",
        strict_ooxml: false,
        styles: None,
        p_pr_template: None,
        r_pr_template: None,
    };
    let xml = serialize_block_xml(&snapshot, &ctx, |_| RelId::parse("rId99").expect("valid"));
    let s = xml.as_str();
    assert!(!s.contains('\x00') && !s.contains('\x0B'));
    assert!(s.contains(r#"<w:t xml:space="preserve">  a&lt;&amp;&gt;b</w:t>"#));
    assert!(s.contains("<w:tab/>"));
    assert!(s.contains("<w:br/>"));
    assert!(s.contains(r#"<w:t xml:space="preserve">d  </w:t>"#));
}

#[test]
fn body_declared_xmlns_and_leading_w_background_preserve_all_paragraphs_and_tables() {
    // Regression for Finding #1: xmlns declared on <w:body> must not be evicted when <w:pPr>
    // or <w:tblPr> closes at child depth 2, and <w:background> before <w:body> must not pollute ns_stack.
    let xml = concat!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
        r#"xmlns:v="urn:schemas-microsoft-com:vml">"#,
        r#"<w:background w:color="FFFFFF"><v:background xmlns="urn:other:ns" id="_x0000_s1025"/></w:background>"#,
        r#"<w:body xmlns:w2="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w2:p><w2:pPr><w2:jc w2:val="left"/></w2:pPr><w2:r><w2:t>Body xmlns survives</w2:t></w2:r></w2:p>"#,
        r#"<w2:tbl><w2:tblPr><w2:tblW w2:w="5000" w2:type="dxa"/></w2:tblPr>"#,
        r#"<w2:tr><w2:tc><w2:p><w2:r><w2:t>Cell 1</w2:t></w2:r></w2:p></w2:tc></w2:tr></w2:tbl>"#,
        r#"</w:body></w:document>"#
    );

    let parsed = parse_document_body(xml, "/word/document.xml", None, None, None).expect("parse");
    assert_eq!(parsed.blocks.len(), 2);
    assert_eq!(parsed.blocks[0].runs.len(), 1);
    assert_eq!(parsed.blocks[0].runs[0].text, "Body xmlns survives");
    assert_eq!(parsed.blocks[1].table_rows, vec![vec!["Cell 1"]]);
}

#[test]
fn skips_track_changes_textboxes_and_duplicate_mc_choice_siblings() {
    // Regression for Findings #3, #4, #9.
    let xml = concat!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
        r#"xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006">"#,
        r#"<w:body>"#,
        r#"<w:p>"#,
        r#"<w:pPr><w:pStyle w:val="Heading2"/>"#,
        r#"<w:pPrChange w:id="1"><w:pPr><w:pStyle w:val="Heading1"/><w:pBdr><w:bottom w:val="single"/></w:pBdr></w:pPr></w:pPrChange>"#,
        r#"</w:pPr>"#,
        r#"<w:r><w:rPr><w:b/><w:rPrChange w:id="2"><w:rPr><w:i/></w:rPr></w:rPrChange></w:rPr><w:t>Keep </w:t></w:r>"#,
        r#"<w:del w:id="3"><w:r><w:delText>Deleted</w:delText><w:br/></w:r></w:del>"#,
        r#"<w:moveFrom w:id="4"><w:r><w:t>MovedOld</w:t></w:r></w:moveFrom>"#,
        r#"<w:ins w:id="5"><w:r><w:t>Inserted</w:t></w:r></w:ins>"#,
        r#"<w:r><w:drawing><w:txbxContent><w:p><w:r><w:t>TextBoxNoise</w:t></w:r></w:p></w:txbxContent></w:drawing></w:r>"#,
        r#"</w:p>"#,
        r#"<w:p><mc:AlternateContent>"#,
        r#"<mc:Choice Requires="w15"><w:r><w:t>FirstChoice</w:t></w:r></mc:Choice>"#,
        r#"<mc:Choice Requires="w14"><w:r><w:t>SecondChoice</w:t></w:r></mc:Choice>"#,
        r#"<mc:Fallback><w:r><w:t>Fallback</w:t></w:r></mc:Fallback>"#,
        r#"</mc:AlternateContent></w:p>"#,
        r#"<w:sdt><w:sdtContent><w:p><w:r><w:t><![CDATA[Line1]]></w:t><w:tab/><w:br/><w:t>Line2</w:t></w:r>"#,
        r#"<w:del><w:r><w:t>DropMe</w:t></w:r></w:del></w:p></w:sdtContent></w:sdt>"#,
        r#"</w:body></w:document>"#
    );

    let parsed = parse_document_body(xml, "/word/document.xml", None, None, None).expect("parse");
    assert_eq!(parsed.blocks.len(), 3);

    // Track changes + textbox skipped, Heading2 and bold (not italic from rPrChange) preserved.
    assert_eq!(parsed.blocks[0].kind, KIND_HEADING);
    assert_eq!(parsed.blocks[0].heading_level, Some(HeadingLevel::H2));
    assert_eq!(parsed.blocks[0].runs.len(), 2);
    assert_eq!(parsed.blocks[0].runs[0].text, "Keep ");
    assert_eq!(parsed.blocks[0].runs[0].format, TextFormatMask::BOLD);
    assert_eq!(parsed.blocks[0].runs[1].text, "Inserted");
    assert_eq!(parsed.blocks[0].runs[1].format, TextFormatMask::NONE);

    // Only first <mc:Choice> parsed.
    assert_eq!(parsed.blocks[1].runs.len(), 1);
    assert_eq!(parsed.blocks[1].runs[0].text, "FirstChoice");

    // Opaque <w:sdt> handles CData, tab, br, and skips <w:del>.
    assert_eq!(parsed.blocks[2].kind, KIND_RAW_OPAQUE);
    assert_eq!(parsed.blocks[2].runs[0].text, "Line1\t\nLine2");
}

#[test]
fn serializer_strips_lexical_format_from_r_pr_template_and_supports_strict_and_prefixed_ns() {
    // Regression for Findings #2, #5 (missing heading_level default), #7, #8.
    let xml = format!(
        r#"<document xmlns="{WML_NS_STRICT}" xmlns:w="{WML_NS_STRICT}"><w:body><w:p><w:r><w:t>Strict</w:t></w:r></w:p></w:body></document>"#
    );
    let parsed = parse_document_body(&xml, "/word/document.xml", None, None, None).expect("parse");
    // Prefers bound prefix `w` over default xmlns (Finding #7).
    assert_eq!(parsed.wml_prefix, "w");
    assert!(parsed.strict_ooxml);

    // Finding #2: neutral base <w:sz w:val="24"/> preserved on both runs; <w:b/> does NOT leak onto plain run.
    let snapshot = BlockSnapshot {
        block_id: BlockId::parse("b1").expect("valid"),
        kind: KIND_HEADING.to_owned(),
        heading_level: None, // defaults to Heading1 (Finding #5)
        list_ordered: false,
        list_indent: 0,
        list_marker: String::new(),
        code_language: None,
        table_rows: Vec::new(),
        image_part_path: None,
        image_alt: String::new(),
        opaque_tag: String::new(),
        runs: vec![
            LexicalTextRun::formatted("Note:", TextFormatMask::BOLD),
            LexicalTextRun::link(" plain", TextFormatMask::NONE, "https://macro.com"),
        ],
        plain_text: "Note: plain".to_owned(),
    };
    let ctx = SerializeCtx {
        wml_prefix: "w",
        rel_prefix: "",
        strict_ooxml: true,
        styles: None,
        p_pr_template: None,
        r_pr_template: Some(
            r#"<w:rPr><w:b/><w:i/><w:sz w:val="24"/><w:rFonts w:ascii="Courier New"/></w:rPr>"#,
        ),
    };
    let out = serialize_block_xml(&snapshot, &ctx, |_| RelId::parse("rId7").expect("valid"));
    let s = out.as_str();
    assert!(s.contains(r#"<w:pStyle w:val="Heading1"/>"#));
    assert!(s.contains(&format!(r#"xmlns:r="{REL_NS_STRICT}" r:id="rId7""#)));
    // First run has neutral sz + bold, no leaked italic or Courier New.
    assert!(s.contains(
        r#"<w:rPr><w:sz w:val="24"/><w:b/></w:rPr><w:t xml:space="preserve">Note:</w:t>"#
    ));
    // Second run has neutral sz only — zero leaked bold!
    assert!(
        s.contains(r#"<w:rPr><w:sz w:val="24"/></w:rPr><w:t xml:space="preserve"> plain</w:t>"#)
    );

    // Re-audit Finding #2: CODE run on a paragraph with non-monospace Calibri rFonts in template
    // must emit ONLY ONE <w:rFonts> element (Courier New), never duplicate <w:rFonts>.
    let code_snapshot = BlockSnapshot {
        block_id: BlockId::parse("b2").expect("valid"),
        kind: KIND_PARAGRAPH.to_owned(),
        heading_level: None,
        list_ordered: false,
        list_indent: 0,
        list_marker: String::new(),
        code_language: None,
        table_rows: Vec::new(),
        image_part_path: None,
        image_alt: String::new(),
        opaque_tag: String::new(),
        runs: vec![
            LexicalTextRun::plain("Use "),
            LexicalTextRun::formatted("cargo", TextFormatMask::CODE),
        ],
        plain_text: "Use cargo".to_owned(),
    };
    let code_ctx = SerializeCtx {
        wml_prefix: "w",
        rel_prefix: "r",
        strict_ooxml: false,
        styles: None,
        p_pr_template: None,
        r_pr_template: Some(
            r#"<w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="22"/></w:rPr>"#,
        ),
    };
    let code_out = serialize_block_xml(&code_snapshot, &code_ctx, |_| {
        RelId::parse("rId8").expect("valid")
    });
    let cs = code_out.as_str();
    assert!(cs.contains(
        r#"<w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="22"/></w:rPr><w:t xml:space="preserve">Use </w:t>"#
    ));
    assert!(cs.contains(
        r#"<w:rPr><w:sz w:val="22"/><w:rFonts w:ascii="Courier New" w:hAnsi="Courier New"/></w:rPr><w:t xml:space="preserve">cargo</w:t>"#
    ));
}
