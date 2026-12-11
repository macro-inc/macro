use opc_core::RelId;

use super::{
    parse_presentation_slides, parse_slide_shapes, rewrite_presentation_slides, serialize_tx_body,
    splice_tx_bodies,
};

const SAMPLE_PRES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
    r#"<p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>"#,
    r#"<p:sldIdLst><p:sldId id="256" r:id="rId2"/><p:sldId id="257" r:id="rId3"/></p:sldIdLst>"#,
    r#"<p:sldSz cx="9144000" cy="6858000"/>"#,
    r#"</p:presentation>"#
);

const SAMPLE_SLIDE: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
    r#"<p:cSld><p:spTree>"#,
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/>"#,
    r#"<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:pPr algn="ctr"/><a:r><a:rPr b="1"/><a:t>Hello &amp; Welcome</a:t></a:r><a:endParaRPr lang="en-US"/></a:p></p:txBody>"#,
    r#"</p:sp>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Body 2"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/>"#,
    r#"<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>First</a:t></a:r><a:br/><a:r><a:t>Second</a:t></a:r></a:p><a:p><a:r><a:t>Para 2</a:t></a:r></a:p></p:txBody>"#,
    r#"</p:sp>"#,
    r#"</p:spTree></p:cSld></p:sld>"#
);

#[test]
fn parses_and_surgically_rewrites_presentation_slide_list() {
    let parsed = parse_presentation_slides(SAMPLE_PRES, "/ppt/presentation.xml").expect("parse");
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].ooxml_id, 256);
    assert_eq!(parsed[0].rel_id.as_str(), "rId2");
    assert_eq!(parsed[1].ooxml_id, 257);
    assert_eq!(parsed[1].rel_id.as_str(), "rId3");

    let reordered = vec![
        (257, RelId::parse("rId3").expect("valid")),
        (256, RelId::parse("rId2").expect("valid")),
    ];
    let rewritten = rewrite_presentation_slides(SAMPLE_PRES, &reordered, "/ppt/presentation.xml")
        .expect("rewrite");
    assert!(rewritten.contains(r#"<p:sldSz cx="9144000" cy="6858000"/>"#));
    let reparsed = parse_presentation_slides(&rewritten, "/ppt/presentation.xml").expect("reparse");
    assert_eq!(reparsed[0].ooxml_id, 257);
    assert_eq!(reparsed[1].ooxml_id, 256);
}

#[test]
fn parses_shapes_and_splices_only_edited_tx_body() {
    let shapes = parse_slide_shapes(SAMPLE_SLIDE, "/ppt/slides/slide1.xml").expect("parse shapes");
    assert_eq!(shapes.len(), 2);
    assert_eq!(shapes[0].shape_id.as_str(), "2");
    assert_eq!(shapes[0].name, "Title 1");
    assert_eq!(shapes[0].paragraphs, vec!["Hello & Welcome"]);
    assert_eq!(shapes[1].shape_id.as_str(), "3");
    assert_eq!(shapes[1].paragraphs, vec!["First\nSecond", "Para 2"]);

    let new_body = serialize_tx_body(
        &shapes[0].body_tag,
        &shapes[0].body_open_tag,
        &shapes[0].body_head,
        &shapes[0].dml_prefix,
        &["Edited <Title> & More".to_owned()],
        &shapes[0].para_templates,
    );
    let patched = splice_tx_bodies(
        SAMPLE_SLIDE,
        &[(
            shapes[0].tx_body_span.0,
            shapes[0].tx_body_span.1,
            new_body.as_str().to_owned(),
        )],
    );

    // Untouched shape 3's raw txBody stays byte-identical.
    assert!(patched.contains(shapes[1].raw_tx_body.as_str()));
    // Edited shape 2 preserves paragraph/run templates and escapes XML entities.
    assert!(patched.contains(r#"<a:pPr algn="ctr"/>"#));
    assert!(patched.contains(r#"<a:rPr b="1"/>"#));
    assert!(patched.contains("Edited &lt;Title&gt; &amp; More"));

    let reparsed = parse_slide_shapes(&patched, "/ppt/slides/slide1.xml").expect("reparse");
    assert_eq!(reparsed[0].paragraphs, vec!["Edited <Title> & More"]);
    assert_eq!(reparsed[1].paragraphs, vec!["First\nSecond", "Para 2"]);
}

#[test]
fn handles_utf8_bom_and_duplicate_shape_ids() {
    let xml = format!(
        "\u{FEFF}{}",
        concat!(
            r#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
            r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree>"#,
            r#"<p:sp><p:nvSpPr><p:cNvPr id="5" name="A"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:p><a:r><a:t>One</a:t></a:r></a:p></p:txBody></p:sp>"#,
            r#"<p:sp><p:nvSpPr><p:cNvPr id="5" name="B"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:p><a:r><a:t>Two</a:t></a:r></a:p></p:txBody></p:sp>"#,
            r#"</p:spTree></p:cSld></p:sld>"#
        )
    );
    let shapes = parse_slide_shapes(&xml, "/ppt/slides/slide1.xml").expect("parse");
    assert_eq!(shapes.len(), 2);
    assert_eq!(shapes[0].shape_id.as_str(), "5");
    assert_eq!(shapes[1].shape_id.as_str(), "5~2");
    assert_eq!(
        &xml[shapes[0].tx_body_span.0..shapes[0].tx_body_span.1],
        shapes[0].raw_tx_body.as_str()
    );
    assert_eq!(
        &xml[shapes[1].tx_body_span.0..shapes[1].tx_body_span.1],
        shapes[1].raw_tx_body.as_str()
    );
}

#[test]
fn ignores_nested_p14_section_sld_id_lst_inside_ext_lst() {
    let xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:presentation xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:sldIdLst><p:sldId id="256" r:id="rId2"/></p:sldIdLst>"#,
        r#"<p:extLst><p:ext xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main" uri="{521415D9-36F7-43E2-AB2F-B90AF26B5E84}">"#,
        r#"<p14:sectionLst><p14:section name="Intro"><p14:sldIdLst><p14:sldId id="256"/></p14:sldIdLst></p14:section></p14:sectionLst>"#,
        r#"</p:ext></p:extLst></p:presentation>"#
    );
    let slides = parse_presentation_slides(xml, "/ppt/presentation.xml").expect("parse");
    assert_eq!(slides.len(), 1);
    assert_eq!(slides[0].ooxml_id, 256);
    assert_eq!(slides[0].rel_id.as_str(), "rId2");
}

#[test]
fn reconciles_p14_section_lst_on_delete_duplicate_and_reorder() {
    let xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:presentation xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:sldIdLst><p:sldId id="256" r:id="rId1"/><p:sldId id="257" r:id="rId2"/><p:sldId id="258" r:id="rId3"/></p:sldIdLst>"#,
        r#"<p:extLst><p:ext xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main" uri="{521415D9-36F7-43E2-AB2F-B90AF26B5E84}">"#,
        r#"<p14:sectionLst>"#,
        r#"<p14:section name="Intro" id="{1}"><p14:sldIdLst><p14:sldId id="256"/><p14:sldId id="257"/></p14:sldIdLst></p14:section>"#,
        r#"<p14:section name="Body" id="{2}"><p14:sldIdLst><p14:sldId id="258"/></p14:sldIdLst></p14:section>"#,
        r#"</p14:sectionLst></p:ext></p:extLst></p:presentation>"#
    );

    // Delete 257 and insert duplicate 900 after 256.
    let updated = rewrite_presentation_slides(
        xml,
        &[
            (256, RelId::parse("rId1").expect("valid")),
            (900, RelId::parse("rId9").expect("valid")),
            (258, RelId::parse("rId3").expect("valid")),
        ],
        "/ppt/presentation.xml",
    )
    .expect("rewrite");
    assert!(
        updated
            .contains(r#"<p14:sldIdLst><p14:sldId id="256"/><p14:sldId id="900"/></p14:sldIdLst>"#),
        "Intro section should drop 257 and include 900 after 256: {updated}"
    );
    assert!(
        updated.contains(r#"<p14:sldIdLst><p14:sldId id="258"/></p14:sldIdLst>"#),
        "Body section should keep 258: {updated}"
    );
    assert!(!updated.contains(r#"id="257""#));

    // Reorder 258 to the very front -> 256, 257 stay in Intro, 258 moves into Intro before 256, Body becomes empty.
    let reordered = rewrite_presentation_slides(
        xml,
        &[
            (258, RelId::parse("rId3").expect("valid")),
            (256, RelId::parse("rId1").expect("valid")),
            (257, RelId::parse("rId2").expect("valid")),
        ],
        "/ppt/presentation.xml",
    )
    .expect("reorder");
    assert!(
        reordered.contains(r#"<p14:sldIdLst><p14:sldId id="258"/><p14:sldId id="256"/><p14:sldId id="257"/></p14:sldIdLst>"#),
        "Intro section should hold reordered prefix: {reordered}"
    );
    assert!(
        reordered.contains(r#"<p14:section name="Body" id="{2}"><p14:sldIdLst/></p14:section>"#),
        "Body section should become empty self-closing list: {reordered}"
    );
}

#[test]
fn skips_mc_fallback_when_choice_present_and_ignores_non_pml_sp() {
    let slide_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:cSld><p:spTree>"#,
        r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#,
        r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Real Title"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/>"#,
        r#"<p:txBody><a:bodyPr/><a:p><a:r><a:t>Real Slide Text</a:t></a:r></a:p></p:txBody></p:sp>"#,
        r#"<mc:AlternateContent>"#,
        r#"<mc:Choice Requires="cx1"><p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="3" name="Chart"/></p:nvGraphicFramePr></p:graphicFrame></mc:Choice>"#,
        r#"<mc:Fallback><p:sp><p:nvSpPr><p:cNvPr id="4" name="Fallback"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/>"#,
        r#"<p:txBody><a:bodyPr/><a:p><a:r><a:t>This chart isn't available</a:t></a:r></a:p></p:txBody></p:sp></mc:Fallback>"#,
        r#"</mc:AlternateContent>"#,
        r#"</p:spTree></p:cSld>"#,
        r#"<p:extLst><x:sp xmlns:x="http://example.com/custom"><x:txBody><a:p><a:r><a:t>Ignored</a:t></a:r></a:p></x:txBody></x:sp></p:extLst>"#,
        r#"</p:sld>"#
    );

    let shapes = parse_slide_shapes(slide_xml, "/ppt/slides/slide1.xml").expect("parse");
    assert_eq!(shapes.len(), 1);
    assert_eq!(shapes[0].shape_id.as_str(), "2");
    assert_eq!(shapes[0].paragraphs, vec!["Real Slide Text"]);
}

#[test]
fn self_closing_tx_body_and_custom_dml_prefix_emit_schema_valid_xml() {
    let slide_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:sld xmlns:dml="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:cSld><p:spTree>"#,
        r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Empty"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/><p:txBody/></p:sp>"#,
        r#"</p:spTree></p:cSld></p:sld>"#
    );

    let shapes = parse_slide_shapes(slide_xml, "/ppt/slides/slide1.xml").expect("parse");
    assert_eq!(shapes.len(), 1);
    assert_eq!(shapes[0].dml_prefix, "dml");

    let serialized = serialize_tx_body(
        &shapes[0].body_tag,
        &shapes[0].body_open_tag,
        &shapes[0].body_head,
        &shapes[0].dml_prefix,
        &["Hello\x00World\x07!".to_owned()],
        &shapes[0].para_templates,
    );
    assert_eq!(
        serialized.as_str(),
        "<p:txBody><dml:bodyPr/><dml:p><dml:r><dml:t>HelloWorld!</dml:t></dml:r></dml:p></p:txBody>"
    );
}

#[test]
fn local_xmlns_on_sld_id_lst_preserved_and_non_rel_id_ignored() {
    let xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:sldIdLst xmlns:rel="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<p:sldId id="256" xml:id="ignored" rel:id="rId2"/>"#,
        r#"</p:sldIdLst></p:presentation>"#
    );

    let parsed = parse_presentation_slides(xml, "/ppt/presentation.xml").expect("parse");
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].rel_id.as_str(), "rId2");

    let rewritten = rewrite_presentation_slides(
        xml,
        &[
            (256, RelId::parse("rId2").expect("valid")),
            (257, RelId::parse("rId3").expect("valid")),
        ],
        "/ppt/presentation.xml",
    )
    .expect("rewrite");
    assert!(
        rewritten.contains(r#"<p:sldIdLst xmlns:rel="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#),
        "must preserve local xmlns:rel declaration: {rewritten}"
    );
    assert!(rewritten.contains(r#"rel:id="rId3""#));
    let reparsed = parse_presentation_slides(&rewritten, "/ppt/presentation.xml").expect("reparse");
    assert_eq!(reparsed.len(), 2);

    // Reject slide id > MAX_OOXML_SLIDE_ID (2^31 - 1).
    let bad_id_xml = concat!(
        r#"<p:presentation xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:sldIdLst><p:sldId id="2147483648" r:id="rId2"/></p:sldIdLst></p:presentation>"#
    );
    assert!(parse_presentation_slides(bad_id_xml, "/ppt/presentation.xml").is_err());
}
