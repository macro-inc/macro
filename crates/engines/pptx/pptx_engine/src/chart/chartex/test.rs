//! chartEx parsing and drawing, checked against the picture PowerPoint
//! stores as each chart's fallback: a real PowerPoint render.

use super::super::{ChartPart, draw_chart};
use crate::fidelity::compare;
use crate::model::presentation::Presentation;
use crate::path::{Affine, Rect};
use crate::render::raster::rasterize;
use crate::test_support::fonts;

const DENVER: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/corpus/wild/denver-2021-proposed-budget.pptx"
);

/// The Denver deck, or `None` when Git LFS left a pointer in its place.
fn denver() -> Option<Presentation> {
    let bytes = std::fs::read(DENVER).ok()?;
    if crate::fidelity::corpus::is_lfs_pointer(&bytes) {
        return None;
    }
    Presentation::open(bytes).ok()
}

/// Renders a chartEx part of `pres` alone at `width`×`height` pixels for a
/// frame of `frame_w` points; `None` when the engine doesn't draw it.
fn render_chart(
    pres: &mut Presentation,
    part: &str,
    frame: (f32, f32),
    size: (u32, u32),
) -> Option<crate::render::scene::Raster> {
    let ctx = pres.slide_context(4).ok()?;
    let chart = pres.part(part).ok()?;
    let theme_override = chart
        .rels
        .iter()
        .find(|r| r.rel_type.ends_with(super::super::THEME_OVERRIDE_REL))
        .map(|r| chart.rels.resolve(r))
        .and_then(|n| pres.xml(&n).ok());
    let cp = ChartPart {
        doc: &chart.doc,
        rels: &chart.rels,
        theme: &ctx.theme,
        color_map: &ctx.color_map,
        theme_override: theme_override.as_ref(),
    };
    let mut images = NoImages;
    let nodes = draw_chart(
        &cp,
        fonts(),
        &mut images,
        Rect::from_xywh(0.0, 0.0, frame.0, frame.1),
        &Affine::IDENTITY,
    )?;
    Some(rasterize(&nodes, size.0, size.1, size.0 as f32 / frame.0))
}

struct NoImages;
impl crate::render::paint::ImageSource for NoImages {
    fn raster(&mut self, _part: &str) -> Option<std::sync::Arc<crate::render::scene::Raster>> {
        None
    }
}

#[test]
fn waterfall_matches_powerpoints_own_render() {
    let Some(mut pres) = denver() else {
        return;
    };
    let fallback = pres.read_bytes("/ppt/media/image56.png").unwrap();
    let reference = crate::render::image::decode_raster(&fallback).unwrap();
    // The frame: 5598585 × 4290484 EMU.
    let frame = (5_598_585.0 / 12_700.0, 4_290_484.0 / 12_700.0);
    let ours = render_chart(
        &mut pres,
        "/ppt/charts/chartEx1.xml",
        frame,
        (reference.width, reference.height),
    )
    .expect("the waterfall is drawn natively");
    let score = compare(&ours, &reference);
    println!(
        "waterfall SSIM against PowerPoint's render: {:.4}",
        score.ssim
    );
    // The hill-climb target: raise this as the native render gets closer.
    assert!(
        score.ssim > 0.72,
        "SSIM against PowerPoint's render: {}",
        score.ssim
    );
}

/// A waterfall of three changes and a total, as Excel writes it.
const WATERFALL: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><cx:chartSpace xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex"><cx:chartData><cx:data id="0"><cx:strDim type="cat"><cx:lvl ptCount="4"><cx:pt idx="0">Start</cx:pt><cx:pt idx="1">Up</cx:pt><cx:pt idx="2">Down</cx:pt><cx:pt idx="3">End</cx:pt></cx:lvl></cx:strDim><cx:numDim type="val"><cx:lvl ptCount="4" formatCode="General"><cx:pt idx="0">100</cx:pt><cx:pt idx="1">40</cx:pt><cx:pt idx="2">-30</cx:pt><cx:pt idx="3">110</cx:pt></cx:lvl></cx:numDim></cx:data></cx:chartData><cx:chart><cx:plotArea><cx:plotAreaRegion><cx:series layoutId="waterfall"><cx:dataId val="0"/><cx:layoutPr><cx:subtotals><cx:idx val="3"/></cx:subtotals></cx:layoutPr></cx:series></cx:plotAreaRegion><cx:axis id="0"><cx:catScaling gapWidth="0.5"/><cx:tickLabels/></cx:axis><cx:axis id="1"><cx:valScaling/><cx:majorGridlines/><cx:tickLabels/></cx:axis></cx:plotArea></cx:chart></cx:chartSpace>"#;

fn chart_ex_slide(fallback: &str) -> String {
    format!(
        r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:cx1="http://schemas.microsoft.com/office/drawing/2015/9/8/chartex"><mc:Choice Requires="cx1"><p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="4" name="Chart 3"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="6096000" cy="4572000"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/drawing/2014/chartex"><cx:chart xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex" r:id="rId10"/></a:graphicData></a:graphic></p:graphicFrame></mc:Choice><mc:Fallback>{fallback}</mc:Fallback></mc:AlternateContent>"#
    )
}

/// Pixels of the slide's chart frame (the top-left 480 × 360 points at one
/// pixel per point) whose color is near `want`.
fn count_near(r: &crate::render::scene::Raster, want: crate::model::color::Rgba) -> usize {
    let (tr, tg, tb) = (want.r * 255.0, want.g * 255.0, want.b * 255.0);
    let mut n = 0;
    for y in 0..360u32 {
        for x in 0..480u32 {
            let i = ((y * r.width + x) * 4) as usize;
            let d = (f32::from(r.pixels[i]) - tr).abs()
                + (f32::from(r.pixels[i + 1]) - tg).abs()
                + (f32::from(r.pixels[i + 2]) - tb).abs();
            if d < 12.0 {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn a_chart_with_a_text_fallback_is_drawn_natively() {
    let text_box = crate::test_support::text_box(
        5,
        0,
        0,
        6_096_000,
        4_572_000,
        "<a:p><a:r><a:t>This chart isn't available in your version of PowerPoint</a:t></a:r></a:p>",
    );
    let bytes = crate::test_support::deck_with_media(
        &[&chart_ex_slide(&text_box)],
        &[("chartEx1.xml", WATERFALL.as_bytes())],
    );
    let mut pres = Presentation::open(bytes).unwrap();
    let accent1 = crate::model::color::ColorScheme::default().colors[4];
    let r = pres.render_slide(0, 960, fonts()).unwrap();
    // Increases are drawn in accent 1: the bars are there.
    assert!(count_near(&r, accent1) > 500, "no waterfall bars");
}

#[test]
fn a_picture_fallback_stays_powerpoints_own_render() {
    let red_png = crate::render::scene::Raster {
        width: 16,
        height: 16,
        pixels: [255, 0, 0, 255].repeat(256),
    }
    .to_png();
    let pic = r#"<p:pic><p:nvPicPr><p:cNvPr id="5" name="Chart 3"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId11"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="6096000" cy="4572000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#;
    let bytes = crate::test_support::deck_with_media(
        &[&chart_ex_slide(pic)],
        &[
            ("chartEx1.xml", WATERFALL.as_bytes()),
            ("image1.png", &red_png),
        ],
    );
    let mut pres = Presentation::open(bytes).unwrap();
    let r = pres.render_slide(0, 960, fonts()).unwrap();
    let red = crate::model::color::Rgba {
        r: 1.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };
    let n = count_near(&r, red);
    assert!(
        n > 100_000,
        "the fallback picture is drawn ({n} red pixels)"
    );
}

/// Parses a chartEx part in the test deck's theme.
fn model(xml: &str) -> Option<super::super::model::ChartModel> {
    let doc = crate::xml::XmlDoc::parse(xml.as_bytes(), "chartEx").unwrap();
    let rels = crate::opc::Relationships::empty("chartEx");
    let mut p = Presentation::open(crate::test_support::deck(&[""])).unwrap();
    let ctx = p.slide_context(0).unwrap();
    super::parse(&ChartPart {
        doc: &doc,
        rels: &rels,
        theme: &ctx.theme,
        color_map: &ctx.color_map,
        theme_override: None,
    })
}

fn labels(s: &super::super::model::SeriesModel) -> Vec<String> {
    let c = s.cat.as_ref().unwrap();
    (0..c.count)
        .map(|i| c.label(i).unwrap_or_default().to_owned())
        .collect()
}

fn values(s: &super::super::model::SeriesModel) -> Vec<f64> {
    s.val
        .as_ref()
        .unwrap()
        .nums
        .iter()
        .flatten()
        .copied()
        .collect()
}

#[test]
fn a_histogram_bins_its_values() {
    // Fifteen scores from 52 to 98 in bins 10 wide.
    let m = model(include_str!("fixtures/clusteredColumn.xml")).expect("a histogram");
    assert_eq!(m.groups.len(), 1);
    let s = &m.groups[0].series[0];
    assert_eq!(
        labels(s),
        ["[52, 62]", "(62, 72]", "(72, 82]", "(82, 92]", "(92, 102]"]
    );
    assert_eq!(values(s), [3.0, 5.0, 3.0, 3.0, 1.0]);
    assert_eq!(m.groups[0].gap_width, 0.0);
}

#[test]
fn a_pareto_sorts_categories_under_their_running_share() {
    let m = model(include_str!("fixtures/clusteredColumn_pareto.xml")).expect("a pareto");
    assert_eq!(m.groups.len(), 2);
    let bars = &m.groups[0].series[0];
    assert_eq!(
        labels(bars),
        ["Scratches", "Chips", "Cracks", "Dents", "Stains"]
    );
    assert_eq!(values(bars), [40.0, 30.0, 20.0, 10.0, 5.0]);
    let line = &m.groups[1].series[0];
    let shares = values(line);
    assert!((shares[0] - 40.0 / 105.0).abs() < 1e-9);
    assert!((shares[4] - 1.0).abs() < 1e-9);
    assert_eq!(m.groups[1].ax_ids, [super::CAT_AXIS, super::PERCENT_AXIS]);
    let percent = m.axis(super::PERCENT_AXIS).unwrap();
    assert_eq!((percent.min, percent.max), (Some(0.0), Some(1.0)));
}

#[test]
fn a_box_and_whisker_draws_a_box_per_category() {
    // East: 12 14 15 15 16 18 19 41; West: 20 22 23 25 26 30 (QUARTILE.EXC).
    let m = model(include_str!("fixtures/boxWhisker.xml")).expect("a box and whisker");
    let s = &m.groups[0].series[0];
    assert_eq!(labels(s), ["East", "West"]);
    assert_eq!(
        s.spans.as_deref(),
        Some(&[Some((14.25, 18.75)), Some((21.5, 27.0))][..])
    );
    let boxes = s.boxes.as_ref().unwrap();
    let east = boxes.points[0].as_ref().unwrap();
    assert_eq!((east.low, east.high, east.median), (12.0, 19.0, 15.5));
    assert_eq!(east.mean, 18.75);
    // Outliers shown, inner points not (`nonoutliers="0"`).
    assert_eq!(east.dots, [41.0]);
    let west = boxes.points[1].as_ref().unwrap();
    assert_eq!((west.low, west.high, west.median), (20.0, 30.0, 24.0));
    assert!(west.dots.is_empty());
    assert!(boxes.mean_marker && !boxes.mean_line);
    assert_eq!(m.groups[0].gap_width, 50.0);
}

#[test]
fn a_box_and_whisker_keeps_its_values_format_and_means_in_range() {
    let xml = include_str!("fixtures/boxWhisker.xml")
        .replace(r#"formatCode="General""#, r#"formatCode="0%""#);
    let mut m = model(&xml).expect("a box and whisker");
    let s = &m.groups[0].series[0];
    assert_eq!(s.val.as_ref().unwrap().format.as_deref(), Some("0%"));
    // A mean beyond the whiskers and dots still fits on the value axis.
    let east = m.groups[0].series[0].boxes.as_mut().unwrap().points[0]
        .as_mut()
        .unwrap();
    east.mean = 500.0;
    let (_, hi) = super::super::plot::value_extent(&m.groups[0]).unwrap();
    assert!(hi >= 500.0, "extent reaches the mean ({hi})");
}

#[test]
fn an_empty_val_scaling_keeps_the_percent_axis_bounds() {
    let xml = include_str!("fixtures/clusteredColumn_pareto.xml").replace(
        r#"<cx:axis id="2"><cx:valScaling max="1" min="0"/>"#,
        r#"<cx:axis id="2"><cx:valScaling/>"#,
    );
    let m = model(&xml).expect("a pareto");
    let percent = m.axis(super::PERCENT_AXIS).unwrap();
    assert_eq!((percent.min, percent.max), (Some(0.0), Some(1.0)));
}

#[test]
fn chart_wide_text_fills_what_parts_leave_unset() {
    let red = r#"<cx:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="2000" b="1"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:defRPr></a:pPr><a:endParaRPr lang="en-US"/></a:p></cx:txPr></cx:chartSpace>"#;
    let xml = include_str!("fixtures/clusteredColumn.xml").replace("</cx:chartSpace>", red);
    let m = model(&xml).expect("a histogram");
    for a in &m.axes {
        let p = &a.text.props;
        assert_eq!(p.size, Some(20.0));
        assert_eq!(p.bold, Some(true));
        assert_eq!(p.color.map(|c| (c.r, c.g, c.b)), Some((1.0, 0.0, 0.0)));
    }
    let plain = model(include_str!("fixtures/clusteredColumn.xml")).unwrap();
    assert_eq!(plain.axes[0].text.props.size, Some(super::TEXT_SIZE));
    assert_eq!(plain.axes[0].text.props.bold, Some(false));
}

#[test]
fn bin_edges_show_their_own_digits_within_a_bound() {
    use super::edge_text;
    assert_eq!(edge_text(10.0, Some(10.0), None), "10");
    assert_eq!(edge_text(10.25, Some(10.0), None), "10.25");
    assert_eq!(edge_text(0.5, Some(1.0), None), "0.5");
    assert_eq!(edge_text(10.25, Some(10.0), Some("0")), "10");
    // A width too small to label still gives a short label.
    assert!(edge_text(5e-322, Some(5e-324), None).len() <= 2 + super::MAX_EDGE_DECIMALS);
}

#[test]
fn a_treemap_nests_its_categories_under_their_regions() {
    // North: Downtown 30, Airport 20; South: Harbor 25, Mall 15; West 10.
    let m = model(include_str!("fixtures/treemap.xml")).expect("a treemap");
    assert_eq!(m.groups[0].kind, super::super::model::Kind::Treemap);
    let roots = super::super::tiles::roots(&m.groups[0].series[0]);
    let names: Vec<(&str, f64, usize)> = roots
        .iter()
        .map(|n| (n.name.as_str(), n.value, n.children.len()))
        .collect();
    assert_eq!(
        names,
        [("North", 50.0, 2), ("South", 40.0, 2), ("West", 10.0, 0)]
    );
    assert_eq!(roots[0].children[0].name, "Downtown");
}

#[test]
fn every_office_2016_fixture_is_drawn_natively() {
    for xml in [
        include_str!("fixtures/waterfall.xml"),
        include_str!("fixtures/clusteredColumn.xml"),
        include_str!("fixtures/clusteredColumn_pareto.xml"),
        include_str!("fixtures/funnel.xml"),
        include_str!("fixtures/boxWhisker.xml"),
        include_str!("fixtures/treemap.xml"),
        include_str!("fixtures/sunburst.xml"),
    ] {
        assert!(model(xml).is_some());
    }
}

#[test]
#[ignore = "writes renders to the temp dir for review"]
fn shots() {
    let dir = std::env::temp_dir().join("chartex-shots");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, xml) in [
        ("waterfall", include_str!("fixtures/waterfall.xml")),
        ("histogram", include_str!("fixtures/clusteredColumn.xml")),
        (
            "pareto",
            include_str!("fixtures/clusteredColumn_pareto.xml"),
        ),
        ("funnel", include_str!("fixtures/funnel.xml")),
        ("box-whisker", include_str!("fixtures/boxWhisker.xml")),
        ("treemap", include_str!("fixtures/treemap.xml")),
        ("sunburst", include_str!("fixtures/sunburst.xml")),
    ] {
        let bytes = crate::test_support::deck_with_media(
            &[&chart_ex_slide(&crate::test_support::text_box(
                5, 0, 0, 6_096_000, 4_572_000, "",
            ))],
            &[("chartEx1.xml", xml.as_bytes())],
        );
        let mut pres = Presentation::open(bytes).unwrap();
        let png = pres.render_slide(0, 960, fonts()).unwrap().to_png();
        std::fs::write(dir.join(format!("{name}.png")), png).unwrap();
    }
}
