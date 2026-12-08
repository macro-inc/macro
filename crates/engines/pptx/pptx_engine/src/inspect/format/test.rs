use super::*;
use crate::Presentation;
use crate::inspect::ShapeOutline;
use crate::test_support::{deck, text_box};

fn styled_rect(id: u32, sp_pr_line: &str) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Rectangle {id}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="1270000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>{sp_pr_line}</p:spPr><p:style><a:lnRef idx="2"><a:schemeClr val="accent1"/></a:lnRef><a:fillRef idx="1"><a:schemeClr val="accent1"/></a:fillRef><a:effectRef idx="0"><a:schemeClr val="accent1"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></p:style></p:sp>"#
    )
}

fn shape(pres: &mut Presentation, id: u32) -> ShapeOutline {
    let slide = pres.slide_outline(0).unwrap();
    slide.shapes.into_iter().find(|s| s.id == id).unwrap()
}

#[test]
fn a_styled_shape_reports_the_line_and_fill_its_style_gives_it() {
    let shapes = styled_rect(4, "")
        + &styled_rect(
            5,
            r#"<a:ln w="38100"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill><a:prstDash val="sysDot"/><a:tailEnd type="triangle"/></a:ln>"#,
        )
        + &styled_rect(6, r#"<a:ln><a:noFill/></a:ln>"#);
    let mut pres = Presentation::open(deck(&[&shapes])).unwrap();

    let inherited = shape(&mut pres, 4);
    assert_eq!(inherited.fill_kind, Some(FillKind::Solid));
    assert_eq!(inherited.fill.as_deref(), Some("#4472C4"));
    assert_eq!(
        inherited.line,
        Some(LineOutline {
            none: false,
            kind: FillKind::Solid,
            color: Some("#4472C4".into()),
            width: 1.0,
            dash: "solid",
            head: "none",
            tail: "none",
        })
    );

    let own = shape(&mut pres, 5).line.unwrap();
    assert_eq!(
        (own.color.as_deref(), own.width, own.dash, own.tail),
        (Some("#FF0000"), 3.0, "sysDot", "triangle")
    );

    let none = shape(&mut pres, 6).line.unwrap();
    assert!(none.none);
    assert_eq!(none.kind, FillKind::None);
}

#[test]
fn a_placeholder_reports_the_text_box_its_layout_and_master_give_it() {
    let title = r#"<p:sp><p:nvSpPr><p:cNvPr id="5" name="Title 1"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"/><a:t>Title</a:t></a:r></a:p></p:txBody></p:sp>"#;
    let shapes = title.to_owned()
        + &text_box(
            2,
            0,
            0,
            1_270_000,
            1_270_000,
            r#"<a:p><a:r><a:rPr lang="en-US"/><a:t>Box</a:t></a:r></a:p>"#,
        );
    let mut pres = Presentation::open(deck(&[&shapes])).unwrap();
    assert_eq!(
        shape(&mut pres, 5).body,
        Some(BodyOutline {
            anchor: "middle",
            insets: [7.2, 3.6, 7.2, 3.6],
            wrap: true,
            columns: 1,
            autofit: "shrink",
        })
    );
    let text = shape(&mut pres, 2).body.unwrap();
    assert_eq!((text.anchor, text.autofit), ("top", "resize"));
}

#[test]
fn a_slide_reports_the_background_it_shows() {
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    assert_eq!(
        pres.slide_outline(0).unwrap().background,
        BackgroundOutline {
            kind: FillKind::Solid,
            color: Some("#FFFFFF".into()),
            alpha: None,
            gradient: None,
            own: false,
        }
    );
}

#[test]
fn a_paragraph_reports_its_effective_alignment_indents_and_spacing() {
    let body = r#"<a:p><a:pPr marL="457200" indent="-228600" algn="ctr"><a:spcBef><a:spcPts val="1200"/></a:spcBef><a:lnSpc><a:spcPct val="150000"/></a:lnSpc></a:pPr><a:r><a:rPr lang="en-US"/><a:t>Own</a:t></a:r></a:p><a:p><a:r><a:rPr lang="en-US"/><a:t>Plain</a:t></a:r></a:p>"#;
    let shapes = text_box(2, 0, 0, 2_540_000, 1_270_000, body);
    let mut pres = Presentation::open(deck(&[&shapes])).unwrap();
    let paragraphs = shape(&mut pres, 2).paragraphs;
    assert_eq!(
        paragraphs[0].format,
        Some(ParagraphFormatOutline {
            align: "center",
            margin_left: 36.0,
            indent: -18.0,
            space_before: Some(12.0),
            space_after: Some(0.0),
            line_spacing: Some(1.5),
            line_spacing_points: None,
        })
    );
    let plain = paragraphs[1].format.as_ref().unwrap();
    assert_eq!(
        (plain.align, plain.margin_left, plain.line_spacing),
        ("left", 0.0, Some(1.0))
    );
}

#[test]
fn a_shape_reports_its_fill_transparency_and_gradient() {
    let shapes = styled_rect(
        4,
        r#"<a:solidFill><a:srgbClr val="FF0000"><a:alpha val="40000"/></a:srgbClr></a:solidFill>"#,
    ) + &styled_rect(
        5,
        r#"<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst><a:lin ang="2700000" scaled="0"/></a:gradFill>"#,
    ) + &styled_rect(6, r#"<a:solidFill><a:srgbClr val="00FF00"/></a:solidFill>"#);
    let mut pres = Presentation::open(deck(&[&shapes])).unwrap();

    let translucent = shape(&mut pres, 4);
    assert_eq!(translucent.fill.as_deref(), Some("#FF0000"));
    assert!((translucent.fill_alpha.unwrap() - 0.4).abs() < 1e-4);
    assert_eq!(translucent.fill_gradient, None);

    let gradient = shape(&mut pres, 5).fill_gradient.unwrap();
    assert_eq!(gradient.colors, ["#FF0000", "#0000FF"]);
    assert!((gradient.angle.unwrap() - 45.0).abs() < 1e-4);

    assert_eq!(shape(&mut pres, 6).fill_alpha, None);
}
