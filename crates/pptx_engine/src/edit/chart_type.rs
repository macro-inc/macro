//! `setChartType` and `setSeriesChartType`: rebuild a chart's plots as other
//! chart types.
//!
//! A plot element (`c:barChart`, `c:scatterChart`...) is replaced by one of
//! the target type that takes over the old series, converted to the target's
//! series schema and roles (categories and values become x and y values for
//! scatter and bubble charts, and back), and the plot's data labels. Each
//! type gets the axes it is drawn against, reused (and converted between
//! category and value axes) where the plot area has them. New charts build
//! their plot through the same code.

use super::chart::{
    self, AXES, CHART_ORDER, DLBLS_ORDER, SER_ORDER, child_val, import_chart_fragment,
};
use super::xmlutil::{FILL_NAMES, LN_ORDER, SP_PR_ORDER, replace_fill};
use crate::error::{Error, Result};
use crate::xml::{NodeId, Ns, XmlDoc};

/// The chart types the editor produces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Horizontal bars.
    Bar,
    /// Vertical bars.
    Column,
    /// Lines.
    Line,
    /// A pie.
    Pie,
    /// A doughnut.
    Doughnut,
    /// Filled areas.
    Area,
    /// Points at x and y values.
    Scatter,
    /// Scatter points sized by a third value.
    Bubble,
    /// Values on spokes around a center.
    Radar,
    /// High, low, and close (and open) prices per category.
    Stock,
    /// A surface over categories and series.
    Surface,
}

/// How a plot combines its series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Grouping {
    /// Side by side (bars).
    Clustered,
    /// On top of each other.
    Stacked,
    /// On top of each other, scaled to 100%.
    PercentStacked,
    /// Each against the axis (lines and areas).
    Standard,
}

/// How a scatter chart draws its series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScatterStyle {
    /// Markers only.
    Marker,
    /// Straight lines with markers.
    LineMarker,
    /// Straight lines.
    Line,
    /// Smooth lines with markers.
    SmoothMarker,
    /// Smooth lines.
    Smooth,
}

/// How a radar chart draws its series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RadarStyle {
    /// Lines.
    Standard,
    /// Lines with markers.
    Marker,
    /// Filled areas.
    Filled,
}

/// The variant of a chart type that has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Style {
    /// The type has no variants.
    Plain,
    /// A scatter chart's lines and markers.
    Scatter(ScatterStyle),
    /// A radar chart's lines, markers, or fill.
    Radar(RadarStyle),
    /// A surface chart: wireframe or filled, 3-D or seen from above (contour).
    Surface {
        /// Only the grid lines are drawn.
        wireframe: bool,
        /// Drawn in perspective rather than from above.
        three_d: bool,
    },
}

/// The axes a chart type is drawn against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axes {
    /// None (pies and doughnuts).
    None,
    /// A category and a value axis.
    CategoryValue,
    /// Two value axes, x and y.
    ValueValue,
    /// A category, a value, and a series axis.
    CategoryValueSeries,
}

impl Kind {
    /// Parses a kind name.
    pub(crate) fn parse(name: &str) -> Result<Kind> {
        Ok(match name {
            "bar" => Kind::Bar,
            "column" => Kind::Column,
            "line" => Kind::Line,
            "pie" => Kind::Pie,
            "doughnut" => Kind::Doughnut,
            "area" => Kind::Area,
            "scatter" => Kind::Scatter,
            "bubble" => Kind::Bubble,
            "radar" => Kind::Radar,
            "stock" => Kind::Stock,
            "surface" => Kind::Surface,
            other => {
                return Err(Error::InvalidEdit(format!(
                    "unknown chart type `{other}` (use bar, column, line, pie, doughnut, area, scatter, bubble, radar, stock, or surface)"
                )));
            }
        })
    }

    /// The kind of an existing plot element, if the editor produces it.
    pub(crate) fn of_plot(doc: &XmlDoc, plot: NodeId) -> Option<Kind> {
        Some(match doc.local(plot) {
            "barChart" | "bar3DChart" if child_val(doc, plot, "barDir") == Some("bar") => Kind::Bar,
            "barChart" | "bar3DChart" => Kind::Column,
            "lineChart" | "line3DChart" => Kind::Line,
            "pieChart" | "pie3DChart" => Kind::Pie,
            "doughnutChart" => Kind::Doughnut,
            "areaChart" | "area3DChart" => Kind::Area,
            "scatterChart" => Kind::Scatter,
            "bubbleChart" => Kind::Bubble,
            "radarChart" => Kind::Radar,
            "stockChart" => Kind::Stock,
            "surfaceChart" | "surface3DChart" => Kind::Surface,
            _ => return None,
        })
    }

    /// Whether new charts (`addShape`) can be this kind: their workbook is
    /// laid out as categories and one column per series.
    pub(crate) fn is_basic(self) -> bool {
        matches!(
            self,
            Kind::Bar | Kind::Column | Kind::Line | Kind::Pie | Kind::Doughnut | Kind::Area
        )
    }

    /// Whether the kind can share a chart with others as a combination.
    pub(crate) fn combines(self) -> bool {
        matches!(self, Kind::Bar | Kind::Column | Kind::Line | Kind::Area)
    }

    fn axes(self) -> Axes {
        match self {
            Kind::Pie | Kind::Doughnut => Axes::None,
            Kind::Scatter | Kind::Bubble => Axes::ValueValue,
            Kind::Surface => Axes::CategoryValueSeries,
            _ => Axes::CategoryValue,
        }
    }

    fn has_grouping(self) -> bool {
        matches!(self, Kind::Bar | Kind::Column | Kind::Line | Kind::Area)
    }

    fn is_bar(self) -> bool {
        matches!(self, Kind::Bar | Kind::Column)
    }

    /// Whether series hold x and y values (`c:xVal`, `c:yVal`).
    fn is_xy(self) -> bool {
        matches!(self, Kind::Scatter | Kind::Bubble)
    }

    /// Whether points (rather than series) get the automatic colors.
    pub(crate) fn varies_colors(self) -> bool {
        matches!(self, Kind::Pie | Kind::Doughnut)
    }

    /// The series children valid for this kind, in schema order.
    fn series_children(self) -> &'static [&'static str] {
        match self {
            Kind::Bar | Kind::Column => &[
                "idx",
                "order",
                "tx",
                "spPr",
                "invertIfNegative",
                "pictureOptions",
                "dPt",
                "dLbls",
                "trendline",
                "errBars",
                "cat",
                "val",
                "shape",
                "extLst",
            ],
            Kind::Line | Kind::Stock => &[
                "idx",
                "order",
                "tx",
                "spPr",
                "marker",
                "dPt",
                "dLbls",
                "trendline",
                "errBars",
                "cat",
                "val",
                "smooth",
                "extLst",
            ],
            Kind::Pie | Kind::Doughnut => &[
                "idx",
                "order",
                "tx",
                "spPr",
                "explosion",
                "dPt",
                "dLbls",
                "cat",
                "val",
                "extLst",
            ],
            Kind::Area => &[
                "idx",
                "order",
                "tx",
                "spPr",
                "pictureOptions",
                "dPt",
                "dLbls",
                "trendline",
                "errBars",
                "cat",
                "val",
                "extLst",
            ],
            Kind::Scatter => &[
                "idx",
                "order",
                "tx",
                "spPr",
                "marker",
                "dPt",
                "dLbls",
                "trendline",
                "errBars",
                "xVal",
                "yVal",
                "smooth",
                "extLst",
            ],
            Kind::Bubble => &[
                "idx",
                "order",
                "tx",
                "spPr",
                "invertIfNegative",
                "dPt",
                "dLbls",
                "trendline",
                "errBars",
                "xVal",
                "yVal",
                "bubbleSize",
                "bubble3D",
                "extLst",
            ],
            Kind::Radar => &[
                "idx", "order", "tx", "spPr", "marker", "dPt", "dLbls", "cat", "val", "extLst",
            ],
            Kind::Surface => &["idx", "order", "tx", "spPr", "cat", "val", "extLst"],
        }
    }
}

impl Grouping {
    /// Parses a grouping name.
    fn parse(name: &str) -> Result<Grouping> {
        Ok(match name {
            "clustered" => Grouping::Clustered,
            "stacked" => Grouping::Stacked,
            "percentStacked" => Grouping::PercentStacked,
            "standard" => Grouping::Standard,
            other => {
                return Err(Error::InvalidEdit(format!(
                    "unknown chart grouping `{other}` (use clustered, stacked, percentStacked, or standard)"
                )));
            }
        })
    }

    fn as_str(self) -> &'static str {
        match self {
            Grouping::Clustered => "clustered",
            Grouping::Stacked => "stacked",
            Grouping::PercentStacked => "percentStacked",
            Grouping::Standard => "standard",
        }
    }

    /// The nearest grouping a 2-D plot of `kind` supports.
    fn for_kind(self, kind: Kind) -> Grouping {
        match (self, kind.is_bar()) {
            (Grouping::Standard, true) => Grouping::Clustered,
            (Grouping::Clustered, false) => Grouping::Standard,
            (g, _) => g,
        }
    }

    fn stacked(self) -> bool {
        matches!(self, Grouping::Stacked | Grouping::PercentStacked)
    }
}

impl Style {
    /// Parses `kind`'s style name; without one, the kind's default.
    fn parse(kind: Kind, name: Option<&str>) -> Result<Style> {
        let style = match (kind, name) {
            (Kind::Scatter, None | Some("marker")) => Style::Scatter(ScatterStyle::Marker),
            (Kind::Scatter, Some("lineMarker")) => Style::Scatter(ScatterStyle::LineMarker),
            (Kind::Scatter, Some("line")) => Style::Scatter(ScatterStyle::Line),
            (Kind::Scatter, Some("smoothMarker")) => Style::Scatter(ScatterStyle::SmoothMarker),
            (Kind::Scatter, Some("smooth")) => Style::Scatter(ScatterStyle::Smooth),
            (Kind::Radar, None | Some("standard")) => Style::Radar(RadarStyle::Standard),
            (Kind::Radar, Some("marker")) => Style::Radar(RadarStyle::Marker),
            (Kind::Radar, Some("filled")) => Style::Radar(RadarStyle::Filled),
            (Kind::Surface, None | Some("3d")) => Style::Surface {
                wireframe: false,
                three_d: true,
            },
            (Kind::Surface, Some("wireframe3d")) => Style::Surface {
                wireframe: true,
                three_d: true,
            },
            (Kind::Surface, Some("contour")) => Style::Surface {
                wireframe: false,
                three_d: false,
            },
            (Kind::Surface, Some("wireframeContour")) => Style::Surface {
                wireframe: true,
                three_d: false,
            },
            (_, None) => Style::Plain,
            (_, Some(other)) => {
                let options = match kind {
                    Kind::Scatter => "marker, lineMarker, line, smoothMarker, or smooth",
                    Kind::Radar => "standard, marker, or filled",
                    Kind::Surface => "3d, wireframe3d, contour, or wireframeContour",
                    _ => "none: this chart type has no styles",
                };
                return Err(Error::InvalidEdit(format!(
                    "unknown chart style `{other}` (use {options})"
                )));
            }
        };
        Ok(style)
    }
}

/// The type a plot is rebuilt as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    /// Chart type.
    pub kind: Kind,
    /// Series arrangement (used by bar, line, and area plots).
    pub grouping: Grouping,
    /// The type's variant (scatter, radar, and surface charts).
    pub style: Style,
}

impl Target {
    /// The target for `kind`, `grouping`, and `style`; without a grouping,
    /// the plot's `current` one (when the new kind supports it) or the kind's
    /// default.
    pub(crate) fn new(
        kind: &str,
        grouping: Option<&str>,
        style: Option<&str>,
        current: Option<&str>,
    ) -> Result<Target> {
        let kind = Kind::parse(kind)?;
        let grouping = match grouping {
            Some(g) => Grouping::parse(g)?,
            None => current
                .and_then(|g| Grouping::parse(g).ok())
                .unwrap_or(Grouping::Clustered),
        };
        Ok(Target {
            kind,
            grouping: grouping.for_kind(kind),
            style: Style::parse(kind, style)?,
        })
    }

    /// Whether series take their color from their line (not their fill).
    pub(crate) fn colors_line(self) -> bool {
        match self.kind {
            Kind::Line | Kind::Scatter | Kind::Stock => true,
            Kind::Radar => self.style != Style::Radar(RadarStyle::Filled),
            _ => false,
        }
    }

    /// The plot element name.
    fn element(self) -> &'static str {
        match self.kind {
            Kind::Bar | Kind::Column => "barChart",
            Kind::Line => "lineChart",
            Kind::Pie => "pieChart",
            Kind::Doughnut => "doughnutChart",
            Kind::Area => "areaChart",
            Kind::Scatter => "scatterChart",
            Kind::Bubble => "bubbleChart",
            Kind::Radar => "radarChart",
            Kind::Stock => "stockChart",
            Kind::Surface => match self.style {
                Style::Surface { three_d: true, .. } => "surface3DChart",
                _ => "surfaceChart",
            },
        }
    }
}

/// A series a rebuilt plot takes over.
struct CarriedSeries {
    node: NodeId,
    /// Whether its plot colored it by its line (`None` for a new series).
    colored_by_line: Option<bool>,
}

/// What a rebuilt plot keeps from the plot it replaces.
#[derive(Default)]
struct Carried {
    kind: Option<Kind>,
    grouping: Option<String>,
    series: Vec<CarriedSeries>,
    labels: Option<NodeId>,
    gap_width: Option<String>,
    overlap: Option<String>,
    first_slice: Option<String>,
    hole_size: Option<String>,
    ax_ids: Vec<i64>,
}

impl Carried {
    fn take(doc: &XmlDoc, plot: NodeId) -> Carried {
        let val = |name: &str| child_val(doc, plot, name).map(str::to_owned);
        let colored_by_line = Some(chart::colors_line(doc, plot));
        Carried {
            kind: Kind::of_plot(doc, plot),
            grouping: val("grouping"),
            series: doc
                .children_named(plot, Ns::C, "ser")
                .map(|node| CarriedSeries {
                    node,
                    colored_by_line,
                })
                .collect(),
            labels: doc.child(plot, Ns::C, "dLbls"),
            gap_width: val("gapWidth"),
            overlap: val("overlap"),
            first_slice: val("firstSliceAng"),
            hole_size: val("holeSize"),
            ax_ids: plot_axis_ids(doc, plot),
        }
    }
}

/// The `c:axId`s of a plot.
fn plot_axis_ids(doc: &XmlDoc, plot: NodeId) -> Vec<i64> {
    doc.children_named(plot, Ns::C, "axId")
        .filter_map(|a| doc.attr_i64(a, "val"))
        .collect()
}

/// Creates `<c:{local} val="{val}"/>`.
fn val_element(doc: &mut XmlDoc, local: &str, val: &str) -> NodeId {
    let el = doc.create_element(Ns::C, local);
    doc.set_attr(el, "val", val);
    el
}

/// What a data label shows besides a percentage.
const LABEL_CONTENTS: &[&str] = &["showVal", "showCatName", "showSerName", "showBubbleSize"];

/// Fits a `c:dLbls` (and its per-point `c:dLbl`s) to `to`, as PowerPoint
/// does on a type change: positions are dropped (each type allows different
/// ones), and off a pie or doughnut a percentage becomes the value, its
/// percent number format and the leader lines go.
fn fit_labels(doc: &mut XmlDoc, labels: NodeId, to: Kind) {
    let per_point: Vec<NodeId> = doc.children_named(labels, Ns::C, "dLbl").collect();
    for l in std::iter::once(labels).chain(per_point) {
        doc.remove_children_named(l, Ns::C, "dLblPos");
        if to.varies_colors() {
            continue;
        }
        let on = |doc: &XmlDoc, name: &str| {
            doc.child(l, Ns::C, name)
                .and_then(|c| doc.attr(c, "val"))
                .is_some_and(|v| v == "1" || v == "true")
        };
        if on(doc, "showPercent") {
            if let Some(p) = doc.child(l, Ns::C, "showPercent") {
                doc.set_attr(p, "val", "0");
            }
            if !LABEL_CONTENTS.iter().any(|&n| on(doc, n)) {
                let val = doc.ensure_child(l, Ns::C, "showVal", DLBLS_ORDER);
                doc.set_attr(val, "val", "1");
            }
            let percent_format = doc
                .child(l, Ns::C, "numFmt")
                .and_then(|f| doc.attr(f, "formatCode"))
                .is_some_and(|code| code.contains('%'));
            if percent_format {
                doc.remove_children_named(l, Ns::C, "numFmt");
            }
        }
        doc.remove_children_named(l, Ns::C, "showLeaderLines");
        doc.remove_children_named(l, Ns::C, "leaderLines");
    }
}

/// Whether an `a:ln` (or `spPr`) has a visible fill choice.
fn visible_fill(doc: &XmlDoc, node: NodeId) -> Option<NodeId> {
    doc.children(node).find(|&c| {
        doc.ns(c) == Ns::A && FILL_NAMES.contains(&doc.local(c)) && doc.local(c) != "noFill"
    })
}

/// A fill-colored series becomes a line: its fill color moves to its line.
fn line_from_fill(doc: &mut XmlDoc, ser: NodeId) {
    let Some(sp_pr) = doc.child(ser, Ns::C, "spPr") else {
        return;
    };
    let ln = doc.child(sp_pr, Ns::A, "ln");
    if ln.is_some_and(|l| visible_fill(doc, l).is_some()) {
        return;
    }
    let fill = doc
        .child(sp_pr, Ns::A, "solidFill")
        .map(|f| doc.deep_clone(f));
    match fill {
        Some(fill) => {
            let ln = doc.ensure_child(sp_pr, Ns::A, "ln", SP_PR_ORDER);
            replace_fill(doc, ln, fill, LN_ORDER);
            if doc.attr(ln, "w").is_none() {
                doc.set_attr(ln, "w", "28575");
                doc.set_attr(ln, "cap", "rnd");
            }
        }
        // An explicitly invisible outline would hide the line; let the automatic one show.
        None => {
            if let Some(ln) = ln {
                doc.remove_children_named(ln, Ns::A, "noFill");
            }
        }
    }
}

/// A line series becomes filled: its line color becomes its fill.
fn fill_from_line(doc: &mut XmlDoc, ser: NodeId) {
    let Some(sp_pr) = doc.child(ser, Ns::C, "spPr") else {
        return;
    };
    let Some(ln) = doc.child(sp_pr, Ns::A, "ln") else {
        return;
    };
    let has_fill = doc
        .children(sp_pr)
        .any(|c| doc.ns(c) == Ns::A && FILL_NAMES.contains(&doc.local(c)));
    if !has_fill && let Some(color) = doc.child(ln, Ns::A, "solidFill") {
        let color = doc.deep_clone(color);
        doc.insert_in_order(sp_pr, color, SP_PR_ORDER);
    }
    // A line series' stroke would outline every bar or slice.
    doc.detach(ln);
}

/// Renames a series' data elements to `to`'s roles: categories and values
/// are a scatter or bubble series' x and y values.
fn convert_roles(doc: &mut XmlDoc, ser: NodeId, to: Kind) {
    let renames = if to.is_xy() {
        [("cat", "xVal"), ("val", "yVal")]
    } else {
        [("xVal", "cat"), ("yVal", "val")]
    };
    for (from, into) in renames {
        if let Some(el) = doc.child(ser, Ns::C, from) {
            doc.rename(el, into);
        }
    }
}

/// Sets a line-drawn series' marker: none, or the automatic one.
fn set_marker(doc: &mut XmlDoc, ser: NodeId, shown: bool) -> Result<()> {
    match (doc.child(ser, Ns::C, "marker"), shown) {
        (None, false) => {
            let marker =
                import_chart_fragment(doc, "<c:marker><c:symbol val=\"none\"/></c:marker>")?;
            doc.insert_in_order(ser, marker, SER_ORDER);
        }
        (Some(m), true) => {
            let hidden = doc
                .child(m, Ns::C, "symbol")
                .and_then(|s| doc.attr(s, "val"))
                == Some("none");
            if hidden {
                doc.detach(m);
            }
        }
        _ => {}
    }
    Ok(())
}

/// Sets a series' `c:smooth`.
fn set_smooth(doc: &mut XmlDoc, ser: NodeId, smooth: bool) {
    let el = doc.ensure_child(ser, Ns::C, "smooth", SER_ORDER);
    doc.set_attr(el, "val", if smooth { "1" } else { "0" });
}

/// Hides (or shows again) a series' connecting line.
fn set_line_hidden(doc: &mut XmlDoc, ser: NodeId, hidden: bool) {
    let sp_pr = doc.ensure_child(ser, Ns::C, "spPr", SER_ORDER);
    let ln = doc.ensure_child(sp_pr, Ns::A, "ln", SP_PR_ORDER);
    let has_no_fill = doc.child(ln, Ns::A, "noFill").is_some();
    if hidden && !has_no_fill {
        if doc.attr(ln, "w").is_none() {
            doc.set_attr(ln, "w", "25400");
        }
        let fill = doc.create_element(Ns::A, "noFill");
        replace_fill(doc, ln, fill, LN_ORDER);
    } else if !hidden && has_no_fill {
        doc.remove_children_named(ln, Ns::A, "noFill");
    }
}

/// Converts a series to the schema and look of `target`; `from_line` says
/// whether it was colored by its line.
fn convert_series(
    doc: &mut XmlDoc,
    ser: NodeId,
    from_line: Option<bool>,
    target: Target,
    position: usize,
    count: usize,
) -> Result<()> {
    let to = target.kind;
    convert_roles(doc, ser, to);
    let allowed = to.series_children();
    let doomed: Vec<NodeId> = doc
        .children(ser)
        .filter(|&c| doc.ns(c) == Ns::C && !allowed.contains(&doc.local(c)))
        .collect();
    for d in doomed {
        doc.detach(d);
    }
    if to != Kind::Area {
        // Only area series may have more than one set of error bars.
        let extra: Vec<NodeId> = doc.children_named(ser, Ns::C, "errBars").skip(1).collect();
        for e in extra {
            doc.detach(e);
        }
    }
    if let Some(labels) = doc.child(ser, Ns::C, "dLbls") {
        fit_labels(doc, labels, to);
    }
    if let Some(from_line) = from_line {
        match (from_line, target.colors_line()) {
            (false, true) => line_from_fill(doc, ser),
            (true, false) => fill_from_line(doc, ser),
            _ => {}
        }
    }
    match (to, target.style) {
        (Kind::Bar | Kind::Column | Kind::Bubble, _)
            if doc.child(ser, Ns::C, "invertIfNegative").is_none() =>
        {
            let el = val_element(doc, "invertIfNegative", "0");
            doc.insert_in_order(ser, el, SER_ORDER);
        }
        (Kind::Line, _) => {
            if doc.child(ser, Ns::C, "marker").is_none() {
                set_marker(doc, ser, false)?;
            }
            if doc.child(ser, Ns::C, "smooth").is_none() {
                set_smooth(doc, ser, false);
            }
        }
        (Kind::Scatter, Style::Scatter(style)) => {
            let markers = matches!(
                style,
                ScatterStyle::Marker | ScatterStyle::LineMarker | ScatterStyle::SmoothMarker
            );
            set_marker(doc, ser, markers)?;
            set_line_hidden(doc, ser, style == ScatterStyle::Marker);
            set_smooth(
                doc,
                ser,
                matches!(style, ScatterStyle::Smooth | ScatterStyle::SmoothMarker),
            );
        }
        (Kind::Radar, Style::Radar(style)) => {
            set_marker(doc, ser, style == RadarStyle::Marker)?;
        }
        (Kind::Stock, _) => {
            // Prices are drawn by the high-low lines (and up-down bars);
            // the close shows as a dash.
            set_line_hidden(doc, ser, true);
            doc.remove_children_named(ser, Ns::C, "marker");
            let close = position + 1 == count;
            let marker = if close {
                "<c:marker><c:symbol val=\"dash\"/><c:size val=\"7\"/></c:marker>"
            } else {
                "<c:marker><c:symbol val=\"none\"/></c:marker>"
            };
            let marker = import_chart_fragment(doc, marker)?;
            doc.insert_in_order(ser, marker, SER_ORDER);
            set_smooth(doc, ser, false);
        }
        _ => {}
    }
    Ok(())
}

/// Axis ids no element of the chart uses yet.
fn fresh_ids<const N: usize>(doc: &XmlDoc) -> [i64; N] {
    let taken: std::collections::HashSet<i64> = doc
        .descendants(doc.root())
        .into_iter()
        .filter(|&n| matches!(doc.local(n), "axId" | "crossAx"))
        .filter_map(|n| doc.attr_i64(n, "val"))
        .collect();
    let mut free = (500_000_001_i64..).filter(|id| !taken.contains(id));
    std::array::from_fn(|i| free.next().unwrap_or(600_000_001 + i as i64))
}

/// A new category axis.
fn category_axis_xml(id: i64, crosses: i64, pos: &str, deleted: bool) -> String {
    let deleted = u8::from(deleted);
    format!(
        "<c:catAx><c:axId val=\"{id}\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"{deleted}\"/><c:axPos val=\"{pos}\"/><c:numFmt formatCode=\"General\" sourceLinked=\"1\"/><c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"{crosses}\"/><c:crosses val=\"autoZero\"/><c:auto val=\"1\"/><c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/><c:noMultiLvlLbl val=\"0\"/></c:catAx>"
    )
}

/// A new value axis; `secondary` ones cross at the maximum, without gridlines.
fn value_axis_xml(id: i64, crosses: i64, pos: &str, between: &str, secondary: bool) -> String {
    let (grid, cross) = if secondary {
        ("", "max")
    } else {
        ("<c:majorGridlines/>", "autoZero")
    };
    format!(
        "<c:valAx><c:axId val=\"{id}\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"{pos}\"/>{grid}<c:numFmt formatCode=\"General\" sourceLinked=\"1\"/><c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"{crosses}\"/><c:crosses val=\"{cross}\"/><c:crossBetween val=\"{between}\"/></c:valAx>"
    )
}

/// A new series axis (3-D surfaces).
fn series_axis_xml(id: i64, crosses: i64) -> String {
    format!(
        "<c:serAx><c:axId val=\"{id}\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:majorTickMark val=\"out\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"{crosses}\"/><c:crosses val=\"autoZero\"/></c:serAx>"
    )
}

/// How a value axis meets the category axis: between categories for bars,
/// lines, and the like, at them for areas and x/y charts.
fn crosses_between(kind: Kind) -> &'static str {
    match kind {
        Kind::Area | Kind::Scatter | Kind::Bubble => "midCat",
        _ => "between",
    }
}
/// The `c:axId` value of an axis element.
fn axis_id(doc: &XmlDoc, axis: NodeId) -> Option<i64> {
    doc.child(axis, Ns::C, "axId")
        .and_then(|a| doc.attr_i64(a, "val"))
}

/// Swaps an axis between the bottom/top and left/right sides.
fn turn_axis(doc: &mut XmlDoc, axis: NodeId) {
    let Some(pos) = doc.child(axis, Ns::C, "axPos") else {
        return;
    };
    let turned = match doc.attr(pos, "val") {
        Some("b") => "l",
        Some("l") => "b",
        Some("t") => "r",
        Some("r") => "t",
        _ => return,
    };
    doc.set_attr(pos, "val", turned);
}

/// Children an axis keeps when it turns between a category and a value axis.
const SHARED_AXIS_CHILDREN: &[&str] = &[
    "axId",
    "scaling",
    "delete",
    "axPos",
    "majorGridlines",
    "minorGridlines",
    "title",
    "numFmt",
    "majorTickMark",
    "minorTickMark",
    "tickLblPos",
    "spPr",
    "txPr",
    "crossAx",
    "crosses",
    "crossesAt",
];

/// Child order of `c:catAx`.
const CAT_AX_ORDER: &[&str] = &[
    "axId",
    "scaling",
    "delete",
    "axPos",
    "majorGridlines",
    "minorGridlines",
    "title",
    "numFmt",
    "majorTickMark",
    "minorTickMark",
    "tickLblPos",
    "spPr",
    "txPr",
    "crossAx",
    "crosses",
    "crossesAt",
    "auto",
    "lblAlgn",
    "lblOffset",
    "tickLblSkip",
    "tickMarkSkip",
    "noMultiLvlLbl",
    "extLst",
];

/// Drops what only a category (or only a value) axis has.
fn keep_shared_children(doc: &mut XmlDoc, axis: NodeId) {
    let doomed: Vec<NodeId> = doc
        .children(axis)
        .filter(|&c| !SHARED_AXIS_CHILDREN.contains(&doc.local(c)))
        .collect();
    for d in doomed {
        doc.detach(d);
    }
}

/// Turns a category axis into a value axis (an x axis); returns whether it changed.
fn to_value_axis(doc: &mut XmlDoc, axis: NodeId) -> bool {
    if doc.local(axis) == "valAx" {
        return false;
    }
    keep_shared_children(doc, axis);
    doc.rename(axis, "valAx");
    true
}

/// Turns a value axis into a category axis; returns whether it changed.
fn to_category_axis(doc: &mut XmlDoc, axis: NodeId) -> bool {
    if matches!(doc.local(axis), "catAx" | "dateAx") {
        return false;
    }
    keep_shared_children(doc, axis);
    doc.rename(axis, "catAx");
    for (local, val) in [
        ("auto", "1"),
        ("lblAlgn", "ctr"),
        ("lblOffset", "100"),
        ("noMultiLvlLbl", "0"),
    ] {
        chart::set_child_val(doc, axis, local, val, CAT_AX_ORDER);
    }
    true
}

/// Inserts axes (`xml` holds one or more) into the plot area.
fn insert_axes(doc: &mut XmlDoc, area: NodeId, xml: &str) -> Result<()> {
    let wrapper = import_chart_fragment(doc, &format!("<w>{xml}</w>"))?;
    let new_axes: Vec<NodeId> = doc.children(wrapper).collect();
    let last_axis = doc
        .children(area)
        .filter(|&c| doc.ns(c) == Ns::C && AXES.contains(&doc.local(c)))
        .last();
    let mut previous = last_axis;
    for a in new_axes {
        match previous {
            Some(p) => doc.insert_after(p, a),
            None => doc.insert_in_order(area, a, &plot_area_order()),
        }
        previous = Some(a);
    }
    Ok(())
}

/// Makes the plot area hold exactly the axes `kind` needs (reusing those
/// with `old_ids`); returns their ids in a plot's `c:axId` order.
fn ensure_axes(doc: &mut XmlDoc, area: NodeId, old_ids: &[i64], kind: Kind) -> Result<Vec<i64>> {
    let axes: Vec<NodeId> = doc
        .children(area)
        .filter(|&c| doc.ns(c) == Ns::C && AXES.contains(&doc.local(c)))
        .collect();
    let candidates: Vec<NodeId> = axes
        .iter()
        .copied()
        .filter(|&a| old_ids.is_empty() || axis_id(doc, a).is_some_and(|id| old_ids.contains(&id)))
        .collect();
    // The axis across (categories or x values), then the values.
    let across = candidates
        .iter()
        .copied()
        .find(|&a| matches!(doc.local(a), "catAx" | "dateAx"))
        .or_else(|| {
            candidates.iter().copied().find(|&a| {
                doc.local(a) == "valAx" && matches!(child_val(doc, a, "axPos"), Some("b" | "t"))
            })
        });
    let values = candidates
        .iter()
        .copied()
        .find(|&a| doc.local(a) == "valAx" && Some(a) != across);
    let series_axis = candidates
        .iter()
        .copied()
        .find(|&a| doc.local(a) == "serAx");
    let shape = kind.axes();
    let keep = match (across, values) {
        (Some(c), Some(v)) if shape != Axes::None => Some((c, v)),
        _ => None,
    };
    let keep_series = series_axis.filter(|_| keep.is_some() && shape == Axes::CategoryValueSeries);
    // A single-plot chart's other axes (secondary pairs, strays) would be unused.
    for a in axes {
        if keep.is_none_or(|(c, v)| a != c && a != v) && Some(a) != keep_series {
            doc.detach(a);
        }
    }
    if shape == Axes::None {
        return Ok(Vec::new());
    }
    let mut ids = match keep {
        Some((c, v)) => {
            let turned = match shape {
                Axes::ValueValue => to_value_axis(doc, c),
                _ => to_category_axis(doc, c),
            };
            if turned || kind.is_xy() {
                chart::set_child_val(doc, v, "crossBetween", crosses_between(kind), VAL_AX_ORDER);
            }
            let (Some(cat_id), Some(val_id)) = (axis_id(doc, c), axis_id(doc, v)) else {
                return Err(Error::InvalidEdit("a chart axis has no id".into()));
            };
            for (axis, crosses) in [(c, val_id), (v, cat_id)] {
                if let Some(x) = doc.child(axis, Ns::C, "crossAx") {
                    doc.set_attr(x, "val", &crosses.to_string());
                }
            }
            let horizontal = matches!(child_val(doc, c, "axPos"), Some("l" | "r"));
            if horizontal != (kind == Kind::Bar) {
                turn_axis(doc, c);
                turn_axis(doc, v);
            }
            vec![cat_id, val_id]
        }
        None => {
            let [across_id, values_id] = fresh_ids::<2>(doc);
            let (across_pos, values_pos) = if kind == Kind::Bar {
                ("l", "b")
            } else {
                ("b", "l")
            };
            let across_xml = if shape == Axes::ValueValue {
                value_axis_xml(across_id, values_id, across_pos, "midCat", false)
                    .replace("<c:majorGridlines/>", "")
            } else {
                category_axis_xml(across_id, values_id, across_pos, false)
            };
            let values_xml = value_axis_xml(
                values_id,
                across_id,
                values_pos,
                crosses_between(kind),
                false,
            );
            insert_axes(doc, area, &format!("{across_xml}{values_xml}"))?;
            vec![across_id, values_id]
        }
    };
    if shape == Axes::CategoryValueSeries {
        let series_id = match keep_series.and_then(|s| axis_id(doc, s)) {
            Some(id) => id,
            None => {
                let [id] = fresh_ids::<1>(doc);
                let values_id = ids.last().copied().unwrap_or_default();
                insert_axes(doc, area, &series_axis_xml(id, values_id))?;
                id
            }
        };
        ids.push(series_id);
    }
    Ok(ids)
}

/// Whether the axis pair `ids` is a secondary one (its value axis crosses at
/// the maximum, on the right).
fn is_secondary(doc: &XmlDoc, area: NodeId, ids: &[i64]) -> bool {
    doc.children_named(area, Ns::C, "valAx")
        .filter(|&a| axis_id(doc, a).is_some_and(|id| ids.contains(&id)))
        .any(|a| child_val(doc, a, "crosses") == Some("max"))
}

/// Removes axes no plot is drawn against.
fn prune_axes(doc: &mut XmlDoc, area: NodeId) {
    let used: Vec<i64> = chart::plots(doc, area)
        .into_iter()
        .flat_map(|p| plot_axis_ids(doc, p))
        .collect();
    let unused: Vec<NodeId> = doc
        .children(area)
        .filter(|&c| doc.ns(c) == Ns::C && AXES.contains(&doc.local(c)))
        .filter(|&a| axis_id(doc, a).is_none_or(|id| !used.contains(&id)))
        .collect();
    for a in unused {
        doc.detach(a);
    }
}
/// Child order of `c:plotArea`: layout, plots, axes, data table, formatting.
fn plot_area_order() -> Vec<&'static str> {
    let mut order = vec![
        "layout",
        "areaChart",
        "area3DChart",
        "lineChart",
        "line3DChart",
        "stockChart",
        "radarChart",
        "scatterChart",
        "pieChart",
        "pie3DChart",
        "doughnutChart",
        "barChart",
        "bar3DChart",
        "ofPieChart",
        "surfaceChart",
        "surface3DChart",
        "bubbleChart",
    ];
    order.extend(AXES);
    order.extend(["dTable", "spPr", "extLst"]);
    order
}

/// Builds a plot element of `target`'s type over `carried`'s series (and
/// labels), without its axes.
fn build_plot(doc: &mut XmlDoc, target: Target, carried: &Carried) -> Result<NodeId> {
    let kind = target.kind;
    let count = carried.series.len();
    if kind == Kind::Stock && !(3..=4).contains(&count) {
        return Err(Error::InvalidEdit(format!(
            "a stock chart needs 3 series (high, low, close) or 4 (open, high, low, close); this chart has {count}"
        )));
    }
    let plot = doc.create_element(Ns::C, target.element());
    let mut head = Vec::new();
    if kind.is_bar() {
        head.push(val_element(
            doc,
            "barDir",
            if kind == Kind::Bar { "bar" } else { "col" },
        ));
    }
    if kind.has_grouping() {
        head.push(val_element(doc, "grouping", target.grouping.as_str()));
    }
    match target.style {
        Style::Scatter(style) => {
            let smooth = matches!(style, ScatterStyle::Smooth | ScatterStyle::SmoothMarker);
            let name = if smooth { "smoothMarker" } else { "lineMarker" };
            head.push(val_element(doc, "scatterStyle", name));
        }
        Style::Radar(style) => {
            let name = if style == RadarStyle::Filled {
                "filled"
            } else {
                "marker"
            };
            head.push(val_element(doc, "radarStyle", name));
        }
        Style::Surface { wireframe, .. } => {
            head.push(val_element(
                doc,
                "wireframe",
                if wireframe { "1" } else { "0" },
            ));
        }
        Style::Plain => {}
    }
    if !matches!(kind, Kind::Stock | Kind::Surface) {
        head.push(val_element(
            doc,
            "varyColors",
            if kind.varies_colors() { "1" } else { "0" },
        ));
    }
    for el in head {
        doc.append_child(plot, el);
    }
    for (i, s) in carried.series.iter().enumerate() {
        convert_series(doc, s.node, s.colored_by_line, target, i, count)?;
        doc.append_child(plot, s.node);
    }
    // Surfaces have no data labels.
    if let Some(labels) = carried.labels.filter(|_| kind != Kind::Surface) {
        fit_labels(doc, labels, kind);
        doc.append_child(plot, labels);
    }
    let was_bar = carried.kind.is_some_and(Kind::is_bar);
    let mut tail = Vec::new();
    match kind {
        Kind::Bar | Kind::Column => {
            let gap = carried
                .gap_width
                .clone()
                .filter(|_| was_bar)
                .unwrap_or_else(|| "150".into());
            tail.push(val_element(doc, "gapWidth", &gap));
            let kept_overlap = carried.overlap.clone().filter(|_| {
                was_bar && carried.grouping.as_deref().is_none_or(|g| g == "clustered")
            });
            match (target.grouping.stacked(), kept_overlap) {
                (true, _) => tail.push(val_element(doc, "overlap", "100")),
                (false, Some(o)) => tail.push(val_element(doc, "overlap", &o)),
                (false, None) => {}
            }
        }
        Kind::Line => tail.push(val_element(doc, "marker", "1")),
        Kind::Pie => {
            let first = carried.first_slice.clone().unwrap_or_else(|| "0".into());
            tail.push(val_element(doc, "firstSliceAng", &first));
        }
        Kind::Doughnut => {
            let first = carried.first_slice.clone().unwrap_or_else(|| "0".into());
            tail.push(val_element(doc, "firstSliceAng", &first));
            let hole = carried.hole_size.clone().unwrap_or_else(|| "50".into());
            tail.push(val_element(doc, "holeSize", &hole));
        }
        Kind::Bubble => {
            tail.push(val_element(doc, "bubbleScale", "100"));
            tail.push(val_element(doc, "showNegBubbles", "0"));
        }
        Kind::Stock => {
            tail.push(doc.create_element(Ns::C, "hiLowLines"));
            if count == 4 {
                tail.push(import_chart_fragment(
                    doc,
                    "<c:upDownBars><c:gapWidth val=\"150\"/><c:upBars/><c:downBars/></c:upDownBars>",
                )?);
            }
        }
        Kind::Area | Kind::Scatter | Kind::Radar | Kind::Surface => {}
    }
    for el in tail {
        doc.append_child(plot, el);
    }
    Ok(plot)
}

/// Gives the chart the 3-D view a surface needs (in perspective, or from
/// above for a contour), and drops a surface's view and walls when the
/// chart stops being one.
fn fit_view(doc: &mut XmlDoc, area: NodeId, target: Target, was_surface: bool) -> Result<()> {
    let Some(element) = doc.parent(area) else {
        return Ok(());
    };
    match target.style {
        Style::Surface { three_d, .. } => {
            let (rot_x, rot_y, perspective) = if three_d { (15, 20, 30) } else { (90, 0, 0) };
            let view = import_chart_fragment(
                doc,
                &format!(
                    "<c:view3D><c:rotX val=\"{rot_x}\"/><c:rotY val=\"{rot_y}\"/><c:rAngAx val=\"0\"/><c:perspective val=\"{perspective}\"/></c:view3D>"
                ),
            )?;
            doc.remove_children_named(element, Ns::C, "view3D");
            doc.insert_in_order(element, view, CHART_ORDER);
        }
        _ if was_surface => {
            for local in ["view3D", "floor", "sideWall", "backWall"] {
                doc.remove_children_named(element, Ns::C, local);
            }
        }
        _ => {}
    }
    Ok(())
}

/// Replaces plot `old` (or, with `None`, creates the plot with one empty
/// series) by a plot of `target`'s type; returns the new plot element.
pub(crate) fn set_plot(
    doc: &mut XmlDoc,
    area: NodeId,
    old: Option<NodeId>,
    target: Target,
) -> Result<NodeId> {
    let carried = match old {
        Some(plot) => Carried::take(doc, plot),
        None => {
            let ser = import_chart_fragment(
                doc,
                "<c:ser><c:idx val=\"0\"/><c:order val=\"0\"/></c:ser>",
            )?;
            Carried {
                series: vec![CarriedSeries {
                    node: ser,
                    colored_by_line: None,
                }],
                ..Carried::default()
            }
        }
    };
    replace_plot(doc, area, old, target, carried)
}

/// Rebuilds a whole chart, every plot of a combination included, as one
/// plot of `target`'s type.
pub(crate) fn set_chart(doc: &mut XmlDoc, area: NodeId, target: Target) -> Result<NodeId> {
    let plots = chart::plots(doc, area);
    // The plot drawn against the primary axes leads.
    let Some(&lead) = plots
        .iter()
        .find(|&&p| !is_secondary(doc, area, &plot_axis_ids(doc, p)))
        .or(plots.first())
    else {
        return Err(Error::InvalidEdit("the chart has no plot".into()));
    };
    let mut carried = Carried::take(doc, lead);
    if plots.len() > 1 {
        carried.series = chart::all_series(doc, area)
            .into_iter()
            .map(|node| CarriedSeries {
                node,
                colored_by_line: doc.parent(node).map(|p| chart::colors_line(doc, p)),
            })
            .collect();
        for &p in plots.iter().filter(|&&p| p != lead) {
            doc.detach(p);
        }
    }
    replace_plot(doc, area, Some(lead), target, carried)
}

fn replace_plot(
    doc: &mut XmlDoc,
    area: NodeId,
    old: Option<NodeId>,
    target: Target,
    carried: Carried,
) -> Result<NodeId> {
    let plot = build_plot(doc, target, &carried)?;
    match old {
        Some(o) => {
            doc.insert_before(o, plot);
            doc.detach(o);
        }
        None => doc.insert_in_order(area, plot, &plot_area_order()),
    }
    let ids = ensure_axes(doc, area, &carried.ax_ids, target.kind)?;
    for id in &ids {
        let el = val_element(doc, "axId", &id.to_string());
        doc.append_child(plot, el);
    }
    if let [_, val, ..] = ids[..] {
        let was_percent = carried.grouping.as_deref() == Some("percentStacked");
        percent_format(
            doc,
            area,
            val,
            target.grouping == Grouping::PercentStacked && target.kind.has_grouping(),
            was_percent,
        );
    }
    fit_view(doc, area, target, carried.kind == Some(Kind::Surface))?;
    Ok(plot)
}

/// `setSeriesChartType`: moves series `index` (in the chart's series order)
/// into a plot of `target`'s type on the primary or `secondary` axes,
/// creating that plot (and a secondary axis pair) when the chart has none,
/// and removing the plot (and axes) it leaves empty. `grouping_given` says
/// whether `target.grouping` was asked for, or may follow an existing plot.
pub(crate) fn set_series_plot(
    doc: &mut XmlDoc,
    area: NodeId,
    index: usize,
    target: Target,
    grouping_given: bool,
    secondary: Option<bool>,
) -> Result<()> {
    if !target.kind.combines() {
        return Err(Error::InvalidEdit(
            "a series can become a bar, column, line, or area series".into(),
        ));
    }
    let plots = chart::plots(doc, area);
    if let Some(&other) = plots
        .iter()
        .find(|&&p| !Kind::of_plot(doc, p).is_some_and(Kind::combines))
    {
        return Err(Error::InvalidEdit(format!(
            "only bar, column, line, and area charts combine; this chart has a `{}` plot",
            doc.local(other)
        )));
    }
    let series = chart::all_series(doc, area);
    let ser = *series.get(index).ok_or_else(|| {
        Error::InvalidEdit(format!(
            "the chart has {} series; there is no series {index}",
            series.len()
        ))
    })?;
    let from = doc
        .parent(ser)
        .ok_or_else(|| Error::InvalidEdit("the series is detached".into()))?;
    let from_ids = plot_axis_ids(doc, from);
    let on_secondary = is_secondary(doc, area, &from_ids);
    let secondary = secondary.unwrap_or(on_secondary);
    let pair = if secondary == on_secondary {
        from_ids.clone()
    } else {
        let existing = plots
            .iter()
            .map(|&p| plot_axis_ids(doc, p))
            .find(|ids| is_secondary(doc, area, ids) == secondary);
        match existing {
            Some(ids) => ids,
            None => {
                let [across, values] = fresh_ids::<2>(doc);
                let xml = if secondary {
                    category_axis_xml(across, values, "b", true)
                        + &value_axis_xml(values, across, "r", "between", true)
                } else {
                    category_axis_xml(across, values, "b", false)
                        + &value_axis_xml(values, across, "l", "between", false)
                };
                insert_axes(doc, area, &xml)?;
                vec![across, values]
            }
        }
    };
    let into = plots.iter().copied().find(|&p| {
        plot_axis_ids(doc, p) == pair
            && Kind::of_plot(doc, p) == Some(target.kind)
            && (!grouping_given || child_val(doc, p, "grouping") == Some(target.grouping.as_str()))
    });
    if into == Some(from) {
        return Ok(());
    }
    let from_line = Some(chart::colors_line(doc, from));
    match into {
        Some(plot) => {
            let grouping = child_val(doc, plot, "grouping")
                .and_then(|g| Grouping::parse(g).ok())
                .unwrap_or(target.grouping);
            let joined = Target { grouping, ..target };
            let last = doc.children_named(plot, Ns::C, "ser").last();
            doc.detach(ser);
            convert_series(doc, ser, from_line, joined, 0, 1)?;
            match last {
                Some(l) => doc.insert_after(l, ser),
                None => doc.append_child(plot, ser),
            }
        }
        None => {
            let carried = Carried {
                kind: Kind::of_plot(doc, from),
                series: vec![CarriedSeries {
                    node: ser,
                    colored_by_line: from_line,
                }],
                ..Carried::default()
            };
            doc.detach(ser);
            let plot = build_plot(doc, target, &carried)?;
            doc.insert_after(from, plot);
            for id in &pair {
                let el = val_element(doc, "axId", &id.to_string());
                doc.append_child(plot, el);
            }
        }
    }
    if doc.children_named(from, Ns::C, "ser").next().is_none() {
        doc.detach(from);
    }
    prune_axes(doc, area);
    promote_lone_secondary(doc, area);
    Ok(())
}

/// When every series has moved to the secondary axes, they become the
/// primary ones: categories shown, values on the left with gridlines.
fn promote_lone_secondary(doc: &mut XmlDoc, area: NodeId) {
    let plots = chart::plots(doc, area);
    let all_secondary = !plots.is_empty()
        && plots
            .iter()
            .all(|&p| is_secondary(doc, area, &plot_axis_ids(doc, p)));
    if !all_secondary {
        return;
    }
    let axes: Vec<NodeId> = doc
        .children(area)
        .filter(|&c| doc.ns(c) == Ns::C && AXES.contains(&doc.local(c)))
        .collect();
    for axis in axes {
        if doc.local(axis) == "valAx" {
            chart::set_child_val(doc, axis, "axPos", "l", VAL_AX_ORDER);
            chart::set_child_val(doc, axis, "crosses", "autoZero", VAL_AX_ORDER);
            if doc.child(axis, Ns::C, "majorGridlines").is_none() {
                let grid = doc.create_element(Ns::C, "majorGridlines");
                doc.insert_in_order(axis, grid, VAL_AX_ORDER);
            }
        } else {
            chart::set_child_val(doc, axis, "delete", "0", CAT_AX_ORDER);
        }
    }
}

/// Child order of `c:valAx`.
const VAL_AX_ORDER: &[&str] = &[
    "axId",
    "scaling",
    "delete",
    "axPos",
    "majorGridlines",
    "minorGridlines",
    "title",
    "numFmt",
    "majorTickMark",
    "minorTickMark",
    "tickLblPos",
    "spPr",
    "txPr",
    "crossAx",
    "crosses",
    "crossesAt",
    "crossBetween",
    "majorUnit",
    "minorUnit",
    "dispUnits",
    "extLst",
];

/// Percent-stacked plots label their value axis in percent (as PowerPoint
/// does when switching to them); leaving one restores the source format.
fn percent_format(doc: &mut XmlDoc, area: NodeId, val_id: i64, percent: bool, was_percent: bool) {
    let Some(axis) = doc
        .children_named(area, Ns::C, "valAx")
        .find(|&a| axis_id(doc, a) == Some(val_id))
    else {
        return;
    };
    let current = doc
        .child(axis, Ns::C, "numFmt")
        .and_then(|f| doc.attr(f, "formatCode"));
    let (code, linked) = if percent {
        ("0%", "0")
    } else if was_percent && current == Some("0%") {
        ("General", "1")
    } else {
        return;
    };
    let fmt = doc.ensure_child(axis, Ns::C, "numFmt", VAL_AX_ORDER);
    doc.set_attr(fmt, "formatCode", code);
    doc.set_attr(fmt, "sourceLinked", linked);
}
