//! Office 2016 charts (`cx:chartSpace`, "chartEx"), read into the same
//! chart model the classic charts use, so layout, axes, labels and legends
//! are shared. Each kind maps onto it:
//!
//! - waterfall: one bar series whose points float from the running total
//!   (`SeriesModel::spans`), with connector lines between the bars;
//! - histogram: a bar per bin (or per category when aggregated), touching;
//! - pareto: the histogram's bars largest first, under a line of their
//!   running share of the total on a secondary percent axis;
//! - funnel: horizontal bars centered on a hidden value axis, the first
//!   category on top;
//! - box and whisker: a floating bar per category from the first to the
//!   third quartile, with whiskers, median, mean and dots
//!   (`SeriesModel::boxes`);
//! - treemap and sunburst: the category levels and sizes of one series,
//!   laid out when drawn (`tiles.rs`).
//!
//! Kinds the engine doesn't draw yet (region maps) return `None`, and the
//! caller draws the chart's fallback.

use super::ChartPart;
use super::model::{
    AxisKind, AxisModel, Blanks, BoxMarks, BoxSeries, ChartModel, DataRef, GroupModel, Grouping,
    Kind, LabelModel, LabelPos, LabelsModel, LegendModel, LegendPos, NumFmt, ParentLabels,
    PointModel, SeriesModel, ShapeProps, Side, TextSpec, TickLabels, TitleModel,
};
use super::parse::{Cx, effective_theme};
use super::plot::default_axis;
use super::statistics::{
    Binning, QuartileMethod, StepKind, bin_labels, box_statistics, histogram_bins, pareto_order,
    sum_by_category, waterfall_steps,
};
use super::style::{Palette, solid_line};
use crate::model::color::{ColorContext, ColorMap};
use crate::model::fill::Fill;
use crate::xml::{NodeId, Ns};

/// Most points read from one data dimension.
const MAX_POINTS: usize = super::model::MAX_POINTS;
/// The category axis id the model gives chartEx plots.
const CAT_AXIS: u32 = 0;
/// The value axis id.
const VAL_AXIS: u32 = 1;
/// A pareto's secondary (percent) value axis id.
const PERCENT_AXIS: u32 = 2;
/// Histogram and pareto bars touch (Excel's default gap).
const HISTOGRAM_GAP: f32 = 0.0;
/// Funnel bars nearly touch (Excel's default gap, 6%).
const FUNNEL_GAP: f32 = 6.0;
/// Width of a pareto's cumulative line (points).
const PARETO_LINE_WIDTH: f32 = 2.25;
/// Box and whisker boxes are a box apart (Excel's default gap, 100%).
const BOX_GAP: f32 = 100.0;
/// Width of whiskers, median lines and mean markers (points).
const BOX_LINE_WIDTH: f32 = 0.75;
/// Waterfall bar gap when `cx:catScaling` sets none (Excel's default, 50%).
const WATERFALL_GAP: f32 = 50.0;
/// Office 2016's automatic gridline and connector line: text color
/// lightened to 85% luminance (`lumMod 15000 lumOff 85000`).
const LIGHT_LINE_LUM: (f64, f64) = (0.15, 0.85);
/// Office 2016's automatic chart text: text color at `lumMod 65000 lumOff 35000`.
const TEXT_LUM: (f64, f64) = (0.65, 0.35);
/// Office 2016's automatic title size (points).
const TITLE_SIZE: f32 = 14.0;
/// Office 2016's automatic size of axis, label and legend text (points).
const TEXT_SIZE: f32 = 9.0;

/// A color with DrawingML `lumMod`/`lumOff` applied.
fn lum(c: crate::model::color::Rgba, (m, o): (f64, f64)) -> crate::model::color::Rgba {
    let (h, s, l) = crate::model::color::rgb_to_hsl(f64::from(c.r), f64::from(c.g), f64::from(c.b));
    let mut out = crate::model::color::hsl_to_rgb(h, s, (l * m + o).clamp(0.0, 1.0));
    out.a = c.a;
    out
}

/// The text a part leaves unset: the chart-wide `cx:txPr` where it sets
/// a property, else Office 2016's automatic text (gray, not bold, at
/// `size`). A chart-wide size scales titles by Office's 14 : 9 ratio.
fn default_text(spec: &mut TextSpec, global: &TextSpec, palette: &Palette, size: f32) {
    let g = &global.props;
    let p = &mut spec.props;
    p.size
        .get_or_insert(g.size.map_or(size, |s| s * size / TEXT_SIZE));
    p.bold.get_or_insert(g.bold.unwrap_or(false));
    p.color
        .get_or_insert(g.color.unwrap_or_else(|| lum(palette.tx1, TEXT_LUM)));
}

/// The chart kinds of `cx:series/@layoutId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChartExKind {
    Waterfall,
    Histogram,
    Pareto,
    BoxWhisker,
    Funnel,
    Treemap,
    Sunburst,
    RegionMap,
}

impl ChartExKind {
    fn from_layout(id: &str) -> Option<Self> {
        Some(match id {
            "waterfall" => Self::Waterfall,
            "clusteredColumn" => Self::Histogram,
            "paretoLine" => Self::Pareto,
            "boxWhisker" => Self::BoxWhisker,
            "funnel" => Self::Funnel,
            "treemap" => Self::Treemap,
            "sunburst" => Self::Sunburst,
            "regionMap" => Self::RegionMap,
            _ => return None,
        })
    }
}

/// One `cx:data` dimension (`cx:strDim` or `cx:numDim`).
struct Dim {
    /// `type`: `cat`, `val`, `size`, `x`, `y`, `colorVal`...
    kind: String,
    data: DataRef,
}

/// Parses a chartEx part into the chart model; `None` when it is not one,
/// or of a kind the engine doesn't draw yet.
pub(crate) fn parse(part: &ChartPart<'_>) -> Option<ChartModel> {
    let doc = part.doc;
    let root = doc.root();
    if !doc.is(root, Ns::CX, "chartSpace") {
        return None;
    }
    let theme = effective_theme(part.theme, part.theme_override);
    let map = doc
        .child(root, Ns::CX, "clrMapOvr")
        .map_or_else(|| part.color_map.clone(), |n| ColorMap::parse(doc, n));
    let colors = ColorContext {
        scheme: &theme.colors,
        map: &map,
        ph_clr: None,
    };
    let cx = Cx {
        doc,
        colors,
        theme: &theme,
        rels: part.rels,
        ns: Ns::CX,
    };
    let chart = cx.kid(root, "chart")?;
    let plot = cx.kid(chart, "plotArea")?;
    let region = cx.kid(plot, "plotAreaRegion")?;
    let series_nodes = cx.kids_named(region, "series");
    let first = *series_nodes.first()?;
    let mut kind = doc
        .attr(first, "layoutId")
        .and_then(ChartExKind::from_layout)?;
    let pareto_line = series_nodes
        .iter()
        .any(|&s| doc.attr(s, "layoutId") == Some("paretoLine"));
    if kind == ChartExKind::Histogram && pareto_line {
        kind = ChartExKind::Pareto;
    }
    let data = data_dims(&cx, root);
    let palette = Palette::new(&cx.colors);
    let light = solid_line(lum(palette.tx1, LIGHT_LINE_LUM), 0.75);
    let axes: Vec<AxisModel> = cx
        .kids_named(plot, "axis")
        .into_iter()
        .filter_map(|a| axis(&cx, a, &light))
        .collect();
    let groups = match kind {
        ChartExKind::Waterfall => vec![waterfall(&cx, first, &data, &axes, &palette, &light)?],
        ChartExKind::Histogram | ChartExKind::Pareto => {
            histogram(&cx, first, &data, &palette, kind == ChartExKind::Pareto)?
        }
        ChartExKind::Funnel => vec![funnel(&cx, first, &data)?],
        ChartExKind::BoxWhisker => vec![box_whisker(&cx, &series_nodes, &data, &palette)?],
        ChartExKind::Treemap => vec![tiles(&cx, first, &data, &palette, Kind::Treemap)?],
        ChartExKind::Sunburst => vec![tiles(&cx, first, &data, &palette, Kind::Sunburst)?],
        _ => return None,
    };
    let mut axes = axes;
    if kind == ChartExKind::Funnel {
        // Categories down the left, first on top; the value axis is hidden.
        for a in &mut axes {
            if a.kind == AxisKind::Cat {
                a.side = Side::Left;
                a.reversed = true;
            }
        }
        if !axes.iter().any(|a| a.id == VAL_AXIS) {
            let mut a = default_axis(VAL_AXIS, AxisKind::Val, Side::Bottom);
            a.cross_ax = Some(CAT_AXIS);
            axes.push(a);
        }
    }
    // A pareto line needs its percent axis even when the part names none.
    if groups.iter().any(|g| g.ax_ids.contains(&PERCENT_AXIS))
        && !axes.iter().any(|a| a.id == PERCENT_AXIS)
    {
        let mut a = default_axis(PERCENT_AXIS, AxisKind::Val, Side::Right);
        a.deleted = false;
        a.tick_labels = TickLabels::NextTo;
        a.cross_ax = Some(CAT_AXIS);
        a.crosses = super::model::Crosses::Max;
        a.min = Some(0.0);
        a.max = Some(1.0);
        a.num_fmt = Some(NumFmt {
            code: "0%".to_owned(),
            linked: false,
        });
        axes.push(a);
    }
    let global = cx.tx_pr(root);
    for a in &mut axes {
        default_text(&mut a.text, &global, &palette, TEXT_SIZE);
    }
    let mut groups = groups;
    for g in &mut groups {
        for s in &mut g.series {
            if let Some(l) = &mut s.labels {
                default_text(&mut l.all.text, &global, &palette, TEXT_SIZE);
            }
        }
    }
    let title = cx.kid(chart, "title").map(|t| {
        let mut t = title(&cx, t);
        default_text(&mut t.tx_pr, &global, &palette, TITLE_SIZE);
        t
    });
    let legend = cx.kid(chart, "legend").map(|l| {
        let mut l = legend(&cx, l);
        default_text(&mut l.text, &global, &palette, TEXT_SIZE);
        l
    });
    let font = theme.resolve_typeface("+mn-lt");
    Some(ChartModel {
        title,
        auto_title_deleted: true,
        groups,
        axes,
        plot_layout: None,
        plot_shape: cx.shape(region),
        data_table: None,
        legend,
        space_shape: cx.shape(root),
        text: global,
        style: 2,
        blanks: Blanks::Gap,
        date1904: false,
        rounded: false,
        palette,
        font: if font.is_empty() {
            "Calibri".to_owned()
        } else {
            font.to_owned()
        },
        rot_x: None,
        rot_y: None,
        depth_percent: None,
        back_wall: ShapeProps::default(),
        side_wall: ShapeProps::default(),
        floor: ShapeProps::default(),
    })
}

/// The dimensions of every `cx:data`, by data id.
fn data_dims(cx: &Cx<'_>, root: NodeId) -> Vec<(u32, Vec<Dim>)> {
    let doc = cx.doc;
    let Some(chart_data) = cx.kid(root, "chartData") else {
        return Vec::new();
    };
    cx.kids_named(chart_data, "data")
        .into_iter()
        .map(|d| {
            let id = doc.attr(d, "id").and_then(|v| v.parse().ok()).unwrap_or(0);
            let dims = doc
                .children(d)
                .filter(|&c| doc.ns(c) == Ns::CX)
                .filter_map(|c| dim(cx, c))
                .collect();
            (id, dims)
        })
        .collect()
}

/// One `cx:strDim`/`cx:numDim`: its first level as the data, deeper levels
/// as outer category levels.
fn dim(cx: &Cx<'_>, node: NodeId) -> Option<Dim> {
    let doc = cx.doc;
    let numeric = match doc.local(node) {
        "numDim" => true,
        "strDim" => false,
        _ => return None,
    };
    let kind = doc.attr(node, "type").unwrap_or("val").to_owned();
    let levels: Vec<(Vec<Option<String>>, Option<String>, usize)> = cx
        .kids_named(node, "lvl")
        .into_iter()
        .map(|l| level(cx, l))
        .collect();
    let (text, format, count) = levels.first().cloned().unwrap_or_default();
    let nums = text
        .iter()
        .map(|t| {
            t.as_deref()
                .and_then(|s| s.trim().parse::<f64>().ok())
                .filter(|v| v.is_finite())
        })
        .collect();
    Some(Dim {
        kind,
        data: DataRef {
            count,
            text,
            nums,
            format,
            point_formats: Vec::new(),
            numeric,
            outer: levels.into_iter().skip(1).map(|l| l.0).collect(),
        },
    })
}

/// A `cx:lvl`: point texts by index, `formatCode`, and point count.
fn level(cx: &Cx<'_>, node: NodeId) -> (Vec<Option<String>>, Option<String>, usize) {
    let doc = cx.doc;
    let count = doc
        .attr(node, "ptCount")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0)
        .min(MAX_POINTS);
    let mut text = vec![None; count];
    for pt in cx.kids_named(node, "pt") {
        let Some(i) = doc.attr(pt, "idx").and_then(|v| v.parse::<usize>().ok()) else {
            continue;
        };
        if i < count {
            text[i] = Some(doc.text(pt));
        }
    }
    let format = doc.attr(node, "formatCode").map(str::to_owned);
    (text, format, count)
}

/// The dimension of `kind` in data `id`.
fn dim_of<'d>(data: &'d [(u32, Vec<Dim>)], id: u32, kind: &str) -> Option<&'d DataRef> {
    data.iter()
        .find(|(d, _)| *d == id)
        .and_then(|(_, dims)| dims.iter().find(|d| d.kind == kind))
        .map(|d| &d.data)
}

/// A `cx:txPr` read as a text spec: its paragraph defaults, filled from its
/// first run or end-of-paragraph properties (where Office keeps the color).
fn text_spec(cx: &Cx<'_>, node: NodeId) -> TextSpec {
    let mut spec = cx.tx_pr(node);
    let doc = cx.doc;
    let Some(p) = cx.kid(node, "txPr").and_then(|t| doc.child(t, Ns::A, "p")) else {
        return spec;
    };
    let run = doc
        .child(p, Ns::A, "r")
        .and_then(|r| doc.child(r, Ns::A, "rPr"))
        .or_else(|| doc.child(p, Ns::A, "endParaRPr"));
    if let Some(r) = run {
        spec.props.inherit(&cx.rpr(r));
    }
    spec
}

fn title(cx: &Cx<'_>, node: NodeId) -> TitleModel {
    let doc = cx.doc;
    let text = cx
        .kid(node, "tx")
        .and_then(|tx| cx.kid(tx, "txData"))
        .and_then(|d| cx.kid(d, "v"))
        .map(|v| doc.text(v));
    // Office writes the title's runs (with their formatting) in its txPr.
    let rich = cx
        .kid(node, "txPr")
        .map(|t| cx.rich(t))
        .filter(|r| r.paras.iter().any(|p| !p.runs.is_empty()));
    TitleModel {
        text_ref: if rich.is_some() { None } else { text },
        rich,
        tx_pr: text_spec(cx, node),
        layout: None,
        overlay: doc
            .attr(node, "overlay")
            .is_some_and(|v| v == "1" || v == "true"),
        shape: cx.shape(node),
    }
}

fn legend(cx: &Cx<'_>, node: NodeId) -> LegendModel {
    let doc = cx.doc;
    LegendModel {
        pos: match doc.attr(node, "pos") {
            Some("l") => LegendPos::Left,
            Some("r") => LegendPos::Right,
            Some("b") => LegendPos::Bottom,
            _ => LegendPos::Top,
        },
        overlay: doc
            .attr(node, "overlay")
            .is_some_and(|v| v == "1" || v == "true"),
        layout: None,
        deleted: Vec::new(),
        entry_text: Vec::new(),
        text: text_spec(cx, node),
        shape: cx.shape(node),
    }
}

/// A `cx:axis`: the category axis (`cx:catScaling`) at the bottom or the
/// value axis (`cx:valScaling`) at the left; `hidden` hides its line and
/// labels but keeps its gridlines.
fn axis(cx: &Cx<'_>, node: NodeId, light: &crate::model::fill::LineProps) -> Option<AxisModel> {
    let doc = cx.doc;
    let id: u32 = doc.attr(node, "id")?.parse().ok()?;
    let hidden = doc
        .attr(node, "hidden")
        .is_some_and(|v| v == "1" || v == "true");
    let val_scaling = cx.kid(node, "valScaling");
    let (kind, side) = match (val_scaling.is_some(), id) {
        (true, PERCENT_AXIS) => (AxisKind::Val, Side::Right),
        (true, _) => (AxisKind::Val, Side::Left),
        (false, _) => (AxisKind::Cat, Side::Bottom),
    };
    let mut a = default_axis(id, kind, side);
    a.deleted = hidden;
    a.tick_labels = if cx.kid(node, "tickLabels").is_some() {
        TickLabels::NextTo
    } else {
        TickLabels::None
    };
    let grid = |name: &str| {
        cx.kid(node, name).map(|g| {
            let mut s = cx.shape(g);
            if s.line.is_none() {
                s.line = Some(light.clone());
            }
            s
        })
    };
    a.major_grid = grid("majorGridlines");
    a.minor_grid = grid("minorGridlines");
    a.text = text_spec(cx, node);
    a.shape = cx.shape(node);
    // Office 2016 axes draw no line unless their spPr sets one.
    if a.shape.line.is_none() {
        a.shape.line = Some(crate::model::fill::LineProps {
            fill: Some(Fill::None),
            ..Default::default()
        });
    }
    a.num_fmt = cx.kid(node, "numFmt").and_then(|n| num_fmt(cx, n));
    a.cross_ax = Some(if id == CAT_AXIS { VAL_AXIS } else { CAT_AXIS });
    if id == PERCENT_AXIS {
        // A pareto's running share: 0 to 100% at the right.
        a.crosses = super::model::Crosses::Max;
        a.min = Some(0.0);
        a.max = Some(1.0);
        if a.num_fmt.is_none() {
            a.num_fmt = Some(NumFmt {
                code: "0%".to_owned(),
                linked: false,
            });
        }
    }
    if let Some(v) = val_scaling {
        let num = |n: &str| {
            doc.attr(v, n)
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|x| x.is_finite())
        };
        // An absent bound keeps the axis default (the percent axis's 0–100%).
        a.min = num("min").or(a.min);
        a.max = num("max").or(a.max);
        a.major_unit = num("majorUnit").filter(|u| *u > 0.0);
        a.minor_unit = num("minorUnit").filter(|u| *u > 0.0);
    } else {
        a.between = Some(true);
        // Category labels sit below the plot, not at the zero line.
        if a.tick_labels == TickLabels::NextTo {
            a.tick_labels = TickLabels::Low;
        }
    }
    Some(a)
}

fn num_fmt(cx: &Cx<'_>, node: NodeId) -> Option<NumFmt> {
    let doc = cx.doc;
    Some(NumFmt {
        code: doc.attr(node, "formatCode")?.to_owned(),
        linked: doc
            .attr(node, "sourceLinked")
            .is_some_and(|v| v == "1" || v == "true"),
    })
}

/// `cx:dataLabels`: the labels of a series (position, number format,
/// text, and which parts show).
fn data_labels(cx: &Cx<'_>, node: NodeId) -> Option<LabelsModel> {
    let doc = cx.doc;
    let d = cx.kid(node, "dataLabels")?;
    let vis = cx.kid(d, "visibility");
    let flag = |n: &str| {
        vis.and_then(|v| doc.attr(v, n))
            .map(|v| v == "1" || v == "true")
    };
    let all = LabelModel {
        show_val: Some(flag("value").unwrap_or(true)),
        show_cat: Some(flag("categoryName").unwrap_or(false)),
        show_ser: Some(flag("seriesName").unwrap_or(false)),
        pos: doc.attr(d, "pos").map(|p| match p {
            "ctr" => LabelPos::Center,
            "inBase" => LabelPos::InBase,
            "inEnd" => LabelPos::InEnd,
            "l" => LabelPos::Left,
            "r" => LabelPos::Right,
            "t" => LabelPos::Top,
            "b" => LabelPos::Bottom,
            _ => LabelPos::OutEnd,
        }),
        num_fmt: cx.kid(d, "numFmt").and_then(|n| num_fmt(cx, n)),
        text: text_spec(cx, d),
        shape: cx.shape(d),
        ..LabelModel::default()
    };
    Some(LabelsModel {
        all,
        points: Vec::new(),
    })
}

/// A group of one series with the chartEx defaults of a bar plot.
fn bar_group(series: SeriesModel, gap_width: f32) -> GroupModel {
    GroupModel {
        kind: Kind::Bar,
        horizontal: false,
        grouping: Grouping::Clustered,
        vary_colors: false,
        gap_width,
        overlap: None,
        hole_size: 0.0,
        first_slice: 0.0,
        style: String::new(),
        markers: false,
        bubble_scale: 100.0,
        show_neg_bubbles: false,
        size_is_width: false,
        series: vec![series],
        ax_ids: vec![CAT_AXIS, VAL_AXIS],
        labels: None,
        hi_low: None,
        drop_lines: None,
        up_down: None,
        is_3d: false,
        gap_depth: 0.0,
        connectors: None,
        parent_labels: ParentLabels::default(),
    }
}

/// The category axis's gap between bars, as a percentage of a bar.
fn gap_width(cx: &Cx<'_>, axes_node: Option<NodeId>, default: f32) -> f32 {
    axes_node
        .and_then(|s| cx.doc.attr(s, "gapWidth"))
        .and_then(|g| g.parse::<f64>().ok())
        .filter(|g| g.is_finite())
        .map_or(default, |g| (g * 100.0).clamp(0.0, 500.0) as f32)
}

/// A waterfall: each value floats from the running total; subtotal points
/// stand on zero. Points without their own fill take Excel's colors
/// (increase, decrease, total: accents 1 to 3) unless the series sets one.
fn waterfall(
    cx: &Cx<'_>,
    node: NodeId,
    data: &[(u32, Vec<Dim>)],
    axes: &[AxisModel],
    palette: &Palette,
    light: &crate::model::fill::LineProps,
) -> Option<GroupModel> {
    let doc = cx.doc;
    let id = cx
        .kid(node, "dataId")
        .and_then(|d| doc.attr(d, "val"))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let val = dim_of(data, id, "val")?.clone();
    let cat = dim_of(data, id, "cat").cloned();
    let layout = cx.kid(node, "layoutPr");
    let totals: Vec<usize> = layout
        .and_then(|l| cx.kid(l, "subtotals"))
        .map(|s| {
            cx.kids_named(s, "idx")
                .into_iter()
                .filter_map(|i| doc.attr(i, "val").and_then(|v| v.parse().ok()))
                .collect()
        })
        .unwrap_or_default();
    let connectors = layout
        .and_then(|l| cx.kid(l, "visibility"))
        .and_then(|v| doc.attr(v, "connectorLines"))
        .is_none_or(|v| v == "1" || v == "true");
    let steps = waterfall_steps(&val.nums, &totals);
    let shape = cx.shape(node);
    let mut points: Vec<PointModel> = cx
        .kids_named(node, "dataPt")
        .into_iter()
        .filter_map(|p| {
            let idx = doc.attr(p, "idx")?.parse().ok()?;
            Some(PointModel {
                idx,
                shape: Some(cx.shape(p)),
                ..PointModel::default()
            })
        })
        .collect();
    if shape.fill.is_none() {
        for (i, step) in steps.iter().enumerate() {
            let Some(step) = step else { continue };
            if points.iter().any(|p| p.idx == i) {
                continue;
            }
            let accent = match step.kind {
                StepKind::Increase => 0,
                StepKind::Decrease => 1,
                StepKind::Total => 2,
            };
            points.push(PointModel {
                idx: i,
                shape: Some(ShapeProps {
                    fill: Some(Fill::Solid(palette.accents[accent])),
                    line: None,
                }),
                ..PointModel::default()
            });
        }
    }
    let label_format = val.format.clone();
    let mut labels = data_labels(cx, node);
    if let Some(l) = &mut labels
        && l.all.num_fmt.is_none()
    {
        l.all.num_fmt = label_format.map(|code| NumFmt { code, linked: true });
    }
    let series = SeriesModel {
        name: cx
            .kid(node, "tx")
            .and_then(|tx| cx.kid(tx, "txData"))
            .and_then(|d| cx.kid(d, "v"))
            .map(|v| doc.text(v)),
        shape,
        points,
        labels,
        cat,
        val: Some(val),
        spans: Some(steps.iter().map(|s| s.map(|s| (s.from, s.to))).collect()),
        ..SeriesModel::default()
    };
    let cat_scaling = axes
        .iter()
        .any(|a| a.kind == AxisKind::Cat)
        .then(|| {
            cx.kids_named(cx.kid(cx.kid(doc.root(), "chart")?, "plotArea")?, "axis")
                .into_iter()
                .find_map(|a| cx.kid(a, "catScaling"))
        })
        .flatten();
    let mut group = bar_group(series, gap_width(cx, cat_scaling, WATERFALL_GAP));
    if connectors {
        group.connectors = Some(ShapeProps {
            fill: None,
            line: Some(light.clone()),
        });
    }
    Some(group)
}

/// The data id a `cx:series` reads.
fn data_id(cx: &Cx<'_>, node: NodeId) -> u32 {
    cx.kid(node, "dataId")
        .and_then(|d| cx.doc.attr(d, "val"))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// `cx:layoutPr/cx:binning` (or none: Scott's rule).
fn binning(cx: &Cx<'_>, layout: Option<NodeId>) -> Binning {
    let doc = cx.doc;
    let Some(b) = layout.and_then(|l| cx.kid(l, "binning")) else {
        return Binning::default();
    };
    let num = |v: Option<&str>| {
        v.and_then(|s| s.parse::<f64>().ok())
            .filter(|x| x.is_finite())
    };
    let val = |name: &str| cx.kid(b, name).and_then(|n| doc.attr(n, "val"));
    Binning {
        size: num(val("binSize")).filter(|s| *s > 0.0),
        count: val("binCount")
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|c| *c >= 1)
            .map(|c| c.min(1_000)),
        underflow: num(doc.attr(b, "underflow")),
        overflow: num(doc.attr(b, "overflow")),
        closed_left: doc.attr(b, "intervalClosed") == Some("l"),
    }
}

/// The most decimals a bin edge label shows.
const MAX_EDGE_DECIMALS: usize = 9;

/// Text of a bin edge: one digit finer than the bins are wide, as Excel
/// labels them, and at least as fine as the edge itself (bins starting at
/// 0.25 label 10.25, not 10); or in the data's number format.
fn edge_text(v: f64, width: Option<f64>, format: Option<&str>) -> String {
    if let Some(code) = format.filter(|c| !c.eq_ignore_ascii_case("general")) {
        return super::numfmt::format(v, code, false);
    }
    let step = width.filter(|w| *w > 0.0).map_or(1.0, |w| w / 10.0);
    let by_width = (-step.log10()).ceil().clamp(0.0, MAX_EDGE_DECIMALS as f64) as usize;
    let by_edge = (0..MAX_EDGE_DECIMALS)
        .find(|&d| {
            let x = v * 10f64.powi(d as i32);
            (x - x.round()).abs() <= 1e-9 * x.abs().max(1.0)
        })
        .unwrap_or(MAX_EDGE_DECIMALS);
    let decimals = by_width.max(by_edge);
    format!("{v:.decimals$}")
}

/// A histogram, or with `pareto` its bars largest first under the running
/// share line: bars per bin of the values, or per category when the series
/// aggregates (`cx:aggregation`).
fn histogram(
    cx: &Cx<'_>,
    node: NodeId,
    data: &[(u32, Vec<Dim>)],
    palette: &Palette,
    pareto: bool,
) -> Option<Vec<GroupModel>> {
    let id = data_id(cx, node);
    let val = dim_of(data, id, "val")?;
    let layout = cx.kid(node, "layoutPr");
    let aggregate = layout.and_then(|l| cx.kid(l, "aggregation")).is_some();
    let (labels, values): (Vec<String>, Vec<f64>) = if aggregate {
        let cats: Vec<String> = dim_of(data, id, "cat")
            .map(|c| {
                (0..val.count)
                    .map(|i| c.label(i).unwrap_or_default().to_owned())
                    .collect()
            })
            .unwrap_or_else(|| vec![String::new(); val.count]);
        sum_by_category(&cats, &val.nums).into_iter().unzip()
    } else {
        let values: Vec<f64> = val.nums.iter().flatten().copied().collect();
        let b = binning(cx, layout);
        let bins = histogram_bins(&values, &b);
        let width = bins
            .iter()
            .find(|bin| bin.edge.is_none() && bin.high > bin.low)
            .map(|bin| bin.high - bin.low);
        let format = |v: f64| edge_text(v, width, val.format.as_deref());
        let labels = bin_labels(&bins, b.closed_left, &format);
        (labels, bins.iter().map(|bin| bin.count as f64).collect())
    };
    let (order, cumulative) = pareto_order(&values);
    let shown: Vec<usize> = if pareto {
        order
    } else {
        (0..values.len()).collect()
    };
    let cat = DataRef {
        count: shown.len(),
        text: shown.iter().map(|&i| Some(labels[i].clone())).collect(),
        nums: vec![None; shown.len()],
        format: None,
        point_formats: Vec::new(),
        numeric: false,
        outer: Vec::new(),
    };
    let counts = DataRef {
        count: shown.len(),
        text: shown.iter().map(|&i| Some(values[i].to_string())).collect(),
        nums: shown.iter().map(|&i| Some(values[i])).collect(),
        format: aggregate.then(|| val.format.clone()).flatten(),
        point_formats: Vec::new(),
        numeric: true,
        outer: Vec::new(),
    };
    let mut shape = cx.shape(node);
    // Touching bars stay apart by a thin outline in the background color.
    if shape.line.is_none() {
        shape.line = Some(solid_line(palette.bg1, 0.75));
    }
    let bars = SeriesModel {
        name: series_name(cx, node),
        shape,
        labels: data_labels(cx, node),
        cat: Some(cat.clone()),
        val: Some(counts),
        ..SeriesModel::default()
    };
    let mut groups = vec![bar_group(bars, HISTOGRAM_GAP)];
    if pareto {
        let line = SeriesModel {
            idx: 1,
            order: 1,
            name: Some("Cumulative %".to_owned()),
            shape: ShapeProps {
                fill: None,
                line: Some(solid_line(palette.accents[1], PARETO_LINE_WIDTH)),
            },
            marker: Some(super::model::MarkerModel {
                symbol: Some(super::model::Symbol::None),
                ..Default::default()
            }),
            cat: Some(cat),
            val: Some(DataRef {
                count: cumulative.len(),
                text: cumulative.iter().map(|c| Some(c.to_string())).collect(),
                nums: cumulative.iter().map(|&c| Some(c)).collect(),
                format: Some("0%".to_owned()),
                point_formats: Vec::new(),
                numeric: true,
                outer: Vec::new(),
            }),
            ..SeriesModel::default()
        };
        let mut g = bar_group(line, 0.0);
        g.kind = Kind::Line;
        g.grouping = Grouping::Standard;
        g.ax_ids = vec![CAT_AXIS, PERCENT_AXIS];
        groups.push(g);
    }
    Some(groups)
}

/// A funnel: each value a horizontal bar centered on zero, labeled inside.
fn funnel(cx: &Cx<'_>, node: NodeId, data: &[(u32, Vec<Dim>)]) -> Option<GroupModel> {
    let id = data_id(cx, node);
    let val = dim_of(data, id, "val")?.clone();
    let spans = val
        .nums
        .iter()
        .map(|v| v.filter(|v| *v > 0.0).map(|v| (-v / 2.0, v / 2.0)))
        .collect();
    let mut labels = data_labels(cx, node);
    if let Some(l) = &mut labels {
        l.all.pos = Some(LabelPos::Center);
    }
    let series = SeriesModel {
        name: series_name(cx, node),
        shape: cx.shape(node),
        labels,
        cat: dim_of(data, id, "cat").cloned(),
        val: Some(val),
        spans: Some(spans),
        ..SeriesModel::default()
    };
    let mut g = bar_group(series, gap_width(cx, cat_scaling(cx), FUNNEL_GAP));
    g.horizontal = true;
    Some(g)
}

/// The category axis's `cx:catScaling`.
fn cat_scaling(cx: &Cx<'_>) -> Option<NodeId> {
    let plot = cx.kid(cx.kid(cx.doc.root(), "chart")?, "plotArea")?;
    cx.kids_named(plot, "axis")
        .into_iter()
        .find_map(|a| cx.kid(a, "catScaling"))
}

/// Box and whisker: per series, a box per category (in the order the
/// categories first appear) from the first to the third quartile of that
/// category's values, with the whiskers, median, mean and dots its
/// `cx:layoutPr` asks for.
fn box_whisker(
    cx: &Cx<'_>,
    nodes: &[NodeId],
    data: &[(u32, Vec<Dim>)],
    palette: &Palette,
) -> Option<GroupModel> {
    let doc = cx.doc;
    let nodes: Vec<NodeId> = nodes
        .iter()
        .copied()
        .filter(|&n| doc.attr(n, "layoutId") == Some("boxWhisker"))
        .collect();
    let values: Vec<Vec<(String, f64)>> = nodes
        .iter()
        .map(|&n| {
            let id = data_id(cx, n);
            let Some(val) = dim_of(data, id, "val") else {
                return Vec::new();
            };
            let cat = dim_of(data, id, "cat");
            (0..val.count)
                .filter_map(|i| {
                    let label = cat.and_then(|c| c.label(i)).unwrap_or_default();
                    Some((label.to_owned(), val.num(i)?))
                })
                .collect()
        })
        .collect();
    let mut cats: Vec<String> = Vec::new();
    for (c, _) in values.iter().flatten() {
        if !cats.contains(c) {
            cats.push(c.clone());
        }
    }
    let cat = DataRef {
        count: cats.len(),
        text: cats.iter().cloned().map(Some).collect(),
        nums: vec![None; cats.len()],
        format: None,
        point_formats: Vec::new(),
        numeric: false,
        outer: Vec::new(),
    };
    let mut group: Option<GroupModel> = None;
    for (k, (&node, values)) in nodes.iter().zip(&values).enumerate() {
        let layout = cx.kid(node, "layoutPr");
        let method = match layout
            .and_then(|l| cx.kid(l, "statistics"))
            .and_then(|s| doc.attr(s, "quartileMethod"))
        {
            Some("inclusive") => QuartileMethod::Inclusive,
            _ => QuartileMethod::Exclusive,
        };
        let vis = layout.and_then(|l| cx.kid(l, "visibility"));
        let shown = |name: &str, default: bool| {
            vis.and_then(|v| doc.attr(v, name))
                .map_or(default, |v| v == "1" || v == "true")
        };
        let (outliers, inner) = (shown("outliers", true), shown("nonoutliers", false));
        let stats: Vec<_> = cats
            .iter()
            .map(|c| {
                let of: Vec<f64> = values
                    .iter()
                    .filter(|(vc, _)| vc == c)
                    .map(|&(_, v)| v)
                    .collect();
                box_statistics(&of, method)
            })
            .collect();
        let mut shape = cx.shape(node);
        let color = match &shape.fill {
            Some(Fill::Solid(c)) => *c,
            _ => palette.accents[k % palette.accents.len()],
        };
        if shape.fill.is_none() {
            shape.fill = Some(Fill::Solid(color));
        }
        let whisker = shape
            .line
            .clone()
            .filter(|l| l.fill.is_some())
            .unwrap_or_else(|| solid_line(color, BOX_LINE_WIDTH));
        let boxes = BoxSeries {
            points: stats
                .iter()
                .map(|s| {
                    s.as_ref().map(|s| BoxMarks {
                        low: s.low,
                        high: s.high,
                        median: s.median,
                        mean: s.mean,
                        dots: [(outliers, &s.outliers), (inner, &s.inner)]
                            .into_iter()
                            .filter(|(on, _)| *on)
                            .flat_map(|(_, v)| v.iter().copied())
                            .collect(),
                    })
                })
                .collect(),
            mean_line: shown("meanLine", false),
            mean_marker: shown("meanMarker", true),
            whisker,
            inner: solid_line(palette.bg1, BOX_LINE_WIDTH),
            dot_fill: Fill::Solid(palette.bg1),
        };
        let medians: Vec<Option<f64>> =
            stats.iter().map(|s| s.as_ref().map(|s| s.median)).collect();
        let series = SeriesModel {
            idx: k,
            order: k,
            name: series_name(cx, node),
            shape,
            cat: Some(cat.clone()),
            val: Some(DataRef {
                count: medians.len(),
                text: medians.iter().map(|m| m.map(|m| m.to_string())).collect(),
                nums: medians,
                // The source values' format labels the value axis.
                format: dim_of(data, data_id(cx, node), "val").and_then(|v| v.format.clone()),
                point_formats: Vec::new(),
                numeric: true,
                outer: Vec::new(),
            }),
            spans: Some(
                stats
                    .iter()
                    .map(|s| s.as_ref().map(|s| (s.q1, s.q3)))
                    .collect(),
            ),
            boxes: Some(boxes),
            ..SeriesModel::default()
        };
        match &mut group {
            Some(g) => g.series.push(series),
            None => group = Some(bar_group(series, gap_width(cx, cat_scaling(cx), BOX_GAP))),
        }
    }
    group
}

/// A treemap or sunburst: one series of category levels and sizes, its
/// labels in the background color (they sit on the colored tiles).
fn tiles(
    cx: &Cx<'_>,
    node: NodeId,
    data: &[(u32, Vec<Dim>)],
    palette: &Palette,
    kind: Kind,
) -> Option<GroupModel> {
    let doc = cx.doc;
    let id = data_id(cx, node);
    let val = dim_of(data, id, "size")
        .or_else(|| dim_of(data, id, "val"))?
        .clone();
    let mut labels = data_labels(cx, node);
    if let Some(l) = &mut labels {
        l.all.text.props.color.get_or_insert(palette.bg1);
    }
    let series = SeriesModel {
        name: series_name(cx, node),
        shape: cx.shape(node),
        labels,
        cat: dim_of(data, id, "cat").cloned(),
        val: Some(val),
        ..SeriesModel::default()
    };
    let mut g = bar_group(series, 0.0);
    g.kind = kind;
    g.ax_ids = Vec::new();
    g.vary_colors = true;
    g.parent_labels = match cx
        .kid(node, "layoutPr")
        .and_then(|l| cx.kid(l, "parentLabelLayout"))
        .and_then(|p| doc.attr(p, "val"))
    {
        Some("overlapping") => ParentLabels::Overlapping,
        Some("none") => ParentLabels::Hidden,
        _ => ParentLabels::Banner,
    };
    Some(g)
}

/// A series' name (`cx:tx/cx:txData/cx:v`).
fn series_name(cx: &Cx<'_>, node: NodeId) -> Option<String> {
    cx.kid(node, "tx")
        .and_then(|tx| cx.kid(tx, "txData"))
        .and_then(|d| cx.kid(d, "v"))
        .map(|v| cx.doc.text(v))
}

#[cfg(test)]
mod test;
