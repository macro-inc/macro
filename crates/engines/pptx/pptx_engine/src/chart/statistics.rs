//! The statistics behind Office 2016's chart types (chartEx): histogram
//! bins, pareto order, quartiles and boxes, waterfall steps, the label
//! hierarchy of treemaps and sunbursts, squarified rectangles, sunburst
//! arcs, and the points a pie-of-pie moves to its second plot.
//!
//! Ported from the spreadsheet's chart engine
//! (`apps/web/src/features/block-spreadsheet/core/chart-statistics.ts`),
//! whose tests are mirrored here so both engines agree.

/// Bins at most, so a tiny width cannot make millions.
const MAX_BINS: usize = 1_000;

/// How a histogram's values are binned (`cx:binning`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Binning {
    /// Bin width.
    pub size: Option<f64>,
    /// Number of bins.
    pub count: Option<usize>,
    /// Values at or below this go to an underflow bin.
    pub underflow: Option<f64>,
    /// Values above this go to an overflow bin.
    pub overflow: Option<f64>,
    /// Bins hold their lower edge instead of their upper one.
    pub closed_left: bool,
}

/// Which edge bin a histogram bin is, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BinEdge {
    /// Values past the underflow edge.
    Under,
    /// Values past the overflow edge.
    Over,
}

/// A histogram bin: values above `low` up to `high`, or the reverse when
/// bins are closed on the left.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HistogramBin {
    pub low: f64,
    pub high: f64,
    pub count: usize,
    pub edge: Option<BinEdge>,
}

/// A quotient, snapped to a whole number when rounding put it just off one.
fn steps(distance: f64, width: f64) -> f64 {
    let quotient = distance / width;
    let whole = quotient.round();
    if (quotient - whole).abs() < 1e-9 * quotient.abs().max(1.0) {
        whole
    } else {
        quotient
    }
}

fn sample_deviation(values: &[f64]) -> f64 {
    if values.len() < 2 {
        return 0.0;
    }
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    let squares: f64 = values.iter().map(|v| (v - mean).powi(2)).sum();
    (squares / (n - 1.0)).sqrt()
}

/// Excel's histogram bins: from the smallest value (or the underflow edge),
/// of the set width, into the set number, or as wide as Scott's normal
/// reference rule, 3.5 standard deviations over the cube root of the count.
pub(crate) fn histogram_bins(values: &[f64], binning: &Binning) -> Vec<HistogramBin> {
    if values.is_empty() {
        return Vec::new();
    }
    let low = values.iter().copied().fold(f64::INFINITY, f64::min);
    let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let start = binning.underflow.unwrap_or(low);
    let end = start.max(binning.overflow.unwrap_or(high));
    let chosen = binning.size.unwrap_or_else(|| match binning.count {
        Some(c) if c > 0 => (end - start) / c as f64,
        _ => 3.5 * sample_deviation(values) / (values.len() as f64).cbrt(),
    });
    let needed = if chosen.is_nan() || chosen <= 0.0 || end == start {
        1
    } else {
        match binning.count {
            Some(c) if c > 0 => c,
            _ => (steps(end - start, chosen).ceil() as usize).max(1),
        }
    };
    // Past the cap, wider bins still cover every value.
    let count = needed.min(MAX_BINS);
    let width = if needed > MAX_BINS {
        (end - start) / MAX_BINS as f64
    } else {
        chosen
    };
    let fixed_count = binning.count.is_some_and(|c| c > 0) || needed > MAX_BINS;
    let mut bins: Vec<HistogramBin> = (0..count)
        .map(|i| HistogramBin {
            low: start + i as f64 * if width > 0.0 { width } else { 0.0 },
            high: if fixed_count && i == count - 1 {
                end
            } else if width > 0.0 {
                start + (i + 1) as f64 * width
            } else {
                end
            },
            count: 0,
            edge: None,
        })
        .collect();
    let mut under = binning.underflow.map(|_| HistogramBin {
        low: start,
        high: start,
        count: 0,
        edge: Some(BinEdge::Under),
    });
    let mut over = binning.overflow.map(|_| HistogramBin {
        low: end,
        high: end,
        count: 0,
        edge: Some(BinEdge::Over),
    });
    let left = binning.closed_left;
    for &value in values {
        if let Some(u) = &mut under
            && (if left { value < start } else { value <= start })
        {
            u.count += 1;
            continue;
        }
        if let Some(o) = &mut over
            && (if left { value >= end } else { value > end })
        {
            o.count += 1;
            continue;
        }
        let at = if width > 0.0 {
            steps(value - start, width)
        } else {
            0.0
        };
        let index = if left { at.floor() } else { at.ceil() - 1.0 };
        let index = index.clamp(0.0, (count - 1) as f64) as usize;
        bins[index].count += 1;
    }
    let mut out = Vec::with_capacity(bins.len() + 2);
    out.extend(under);
    out.append(&mut bins);
    out.extend(over);
    out
}

/// Bins labeled as Excel labels them: `[1, 6]`, `(6, 11]`, `≤3`, `>9`.
pub(crate) fn bin_labels(
    bins: &[HistogramBin],
    closed_left: bool,
    format: &dyn Fn(f64) -> String,
) -> Vec<String> {
    let first = bins.iter().position(|b| b.edge.is_none());
    let last = bins.iter().rposition(|b| b.edge.is_none());
    let underflow = bins.iter().any(|b| b.edge == Some(BinEdge::Under));
    let overflow = bins.iter().any(|b| b.edge == Some(BinEdge::Over));
    bins.iter()
        .enumerate()
        .map(|(i, bin)| match bin.edge {
            Some(BinEdge::Under) => {
                format!(
                    "{}{}",
                    if closed_left { "<" } else { "≤" },
                    format(bin.high)
                )
            }
            Some(BinEdge::Over) => {
                format!("{}{}", if closed_left { "≥" } else { ">" }, format(bin.low))
            }
            None => {
                let range = format!("{}, {}", format(bin.low), format(bin.high));
                if closed_left {
                    if Some(i) == last && !overflow {
                        format!("[{range}]")
                    } else {
                        format!("[{range})")
                    }
                } else if Some(i) == first && !underflow {
                    format!("[{range}]")
                } else {
                    format!("({range}]")
                }
            }
        })
        .collect()
}

/// Values summed by category, in the order categories first appear.
pub(crate) fn sum_by_category(categories: &[String], values: &[Option<f64>]) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = Vec::new();
    for (i, name) in categories.iter().enumerate() {
        let v = values.get(i).copied().flatten().unwrap_or(0.0);
        match out.iter_mut().find(|(n, _)| n == name) {
            Some((_, sum)) => *sum += v,
            None => out.push((name.clone(), v)),
        }
    }
    out
}

/// A pareto chart's order, largest first, and its running share of the total.
pub(crate) fn pareto_order(values: &[f64]) -> (Vec<usize>, Vec<f64>) {
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|&a, &b| values[b].total_cmp(&values[a]));
    let total: f64 = values.iter().map(|v| v.max(0.0)).sum();
    let mut running = 0.0;
    let cumulative = order
        .iter()
        .map(|&i| {
            running += values[i].max(0.0);
            if total > 0.0 { running / total } else { 0.0 }
        })
        .collect();
    (order, cumulative)
}

/// How quartiles are interpolated (`cx:statistics/@quartileMethod`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QuartileMethod {
    /// As QUARTILE.INC.
    Inclusive,
    /// As QUARTILE.EXC, with ranks past either end held at that end.
    Exclusive,
}

/// A quartile (`share` 0.25, 0.5, 0.75) of sorted values; `None` for none.
pub(crate) fn quartile(sorted: &[f64], share: f64, method: QuartileMethod) -> Option<f64> {
    let count = sorted.len();
    let (&first, &last) = (sorted.first()?, sorted.last()?);
    let rank = match method {
        QuartileMethod::Inclusive => (count - 1) as f64 * share,
        QuartileMethod::Exclusive => (count + 1) as f64 * share - 1.0,
    };
    if rank <= 0.0 {
        return Some(first);
    }
    if rank >= (count - 1) as f64 {
        return Some(last);
    }
    let below = rank.floor() as usize;
    let (a, b) = (sorted[below], sorted[below + 1]);
    Some(a + (rank - below as f64) * (b - a))
}

/// A box and its whiskers, as Excel's box and whisker charts draw them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BoxStatistics {
    pub q1: f64,
    pub median: f64,
    pub q3: f64,
    pub mean: f64,
    /// Whisker ends: the outermost values within 1.5 boxes of the box.
    pub low: f64,
    pub high: f64,
    pub outliers: Vec<f64>,
    /// Values within the whiskers.
    pub inner: Vec<f64>,
}

/// The box of `values`; `None` for no values.
pub(crate) fn box_statistics(values: &[f64], method: QuartileMethod) -> Option<BoxStatistics> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let q1 = quartile(&sorted, 0.25, method)?;
    let q3 = quartile(&sorted, 0.75, method)?;
    let median = quartile(&sorted, 0.5, method)?;
    let reach = 1.5 * (q3 - q1);
    let within = |v: f64| v >= q1 - reach && v <= q3 + reach;
    let inner: Vec<f64> = sorted.iter().copied().filter(|&v| within(v)).collect();
    let outliers: Vec<f64> = sorted.iter().copied().filter(|&v| !within(v)).collect();
    Some(BoxStatistics {
        q1,
        median,
        q3,
        mean: sorted.iter().sum::<f64>() / sorted.len() as f64,
        low: inner.first().copied().unwrap_or(q1),
        high: inner.last().copied().unwrap_or(q3),
        outliers,
        inner,
    })
}

/// What a waterfall bar shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StepKind {
    Increase,
    Decrease,
    Total,
}

/// One waterfall bar, from one running total to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WaterfallStep {
    pub from: f64,
    pub to: f64,
    pub kind: StepKind,
}

/// Each waterfall bar: a change floats from the running total; a total
/// (`totals`: point indexes, `cx:subtotals`) stands on zero at its own
/// value, which the running total then continues from.
pub(crate) fn waterfall_steps(
    values: &[Option<f64>],
    totals: &[usize],
) -> Vec<Option<WaterfallStep>> {
    let mut running = 0.0;
    values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let v = (*v)?;
            if totals.contains(&i) {
                running = v;
                return Some(WaterfallStep {
                    from: 0.0,
                    to: v,
                    kind: StepKind::Total,
                });
            }
            let from = running;
            running += v;
            Some(WaterfallStep {
                from,
                to: running,
                kind: if v >= 0.0 {
                    StepKind::Increase
                } else {
                    StepKind::Decrease
                },
            })
        })
        .collect()
}

/// A node of a treemap's or sunburst's label hierarchy.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HierarchyNode {
    pub name: String,
    pub value: f64,
    pub children: Vec<HierarchyNode>,
    /// The point a leaf draws.
    pub point: Option<usize>,
}

/// A tree of each point's path from its root, as treemaps and sunbursts
/// read columns of labels: a blank label continues the row above when a
/// deeper label follows, and otherwise ends the path there. Points without
/// a positive size are left out. Siblings are largest first.
pub(crate) fn hierarchy(paths: &[Vec<String>], sizes: &[Option<f64>]) -> Vec<HierarchyNode> {
    let mut roots: Vec<HierarchyNode> = Vec::new();
    let mut previous: Vec<String> = Vec::new();
    for (point, row) in paths.iter().enumerate() {
        let mut path: Vec<String> = Vec::new();
        for (level, label) in row.iter().enumerate() {
            let label = label.trim();
            if !label.is_empty() {
                path.push(label.to_owned());
            } else if row[level + 1..].iter().any(|d| !d.trim().is_empty()) {
                path.push(previous.get(level).cloned().unwrap_or_default());
            } else {
                break;
            }
        }
        previous = path.clone();
        let Some(size) = sizes.get(point).copied().flatten() else {
            continue;
        };
        if path.is_empty() || size.is_nan() || size <= 0.0 {
            continue;
        }
        let mut siblings = &mut roots;
        let depth_last = path.len() - 1;
        for (depth, name) in path.into_iter().enumerate() {
            let at = match siblings.iter().position(|n| n.name == name) {
                Some(i) => i,
                None => {
                    siblings.push(HierarchyNode {
                        name,
                        value: 0.0,
                        children: Vec::new(),
                        point: None,
                    });
                    siblings.len() - 1
                }
            };
            let node = &mut siblings[at];
            node.value += size;
            if depth == depth_last {
                node.point = Some(point);
            }
            siblings = &mut node.children;
        }
    }
    fn order(nodes: &mut [HierarchyNode]) {
        nodes.sort_by(|a, b| b.value.total_cmp(&a.value));
        for n in nodes {
            order(&mut n.children);
        }
    }
    order(&mut roots);
    roots
}

/// A rectangle in chart coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The golden ratio d3 squarifies to.
const RATIO: f64 = 1.618_033_988_749_895;

/// Rectangles of `rect` with areas in proportion to `values`, largest
/// first, by the squarified treemap algorithm of Bruls, Huizing and van Wijk.
pub(crate) fn squarify(values: &[f64], rect: Area) -> Vec<Area> {
    let mut placed = Vec::with_capacity(values.len());
    let Area {
        mut x,
        mut y,
        w: mut width,
        h: mut height,
    } = rect;
    let mut remaining: f64 = values.iter().sum();
    let mut start = 0;
    while start < values.len() {
        let mut end = start;
        let mut sum = values[end];
        end += 1;
        let (mut smallest, mut largest) = (sum, sum);
        let alpha = (height / width).max(width / height) / (remaining * RATIO);
        let mut beta = sum * sum * alpha;
        let mut worst = (largest / beta).max(beta / smallest);
        while end < values.len() {
            let value = values[end];
            let next = sum + value;
            beta = next * next * alpha;
            let ratio = (largest.max(value) / beta).max(beta / smallest.min(value));
            if ratio > worst {
                break;
            }
            sum = next;
            smallest = smallest.min(value);
            largest = largest.max(value);
            worst = ratio;
            end += 1;
        }
        let share = if remaining != 0.0 {
            sum / remaining
        } else {
            1.0
        };
        // A row along the shorter side, filling the rest of the rectangle's length.
        if width < height {
            let row_h = height * share;
            let mut left = x;
            for &v in &values[start..end] {
                let piece = if sum != 0.0 { width * v / sum } else { 0.0 };
                placed.push(Area {
                    x: left,
                    y,
                    w: piece,
                    h: row_h,
                });
                left += piece;
            }
            y += row_h;
            height -= row_h;
        } else {
            let row_w = width * share;
            let mut top = y;
            for &v in &values[start..end] {
                let piece = if sum != 0.0 { height * v / sum } else { 0.0 };
                placed.push(Area {
                    x,
                    y: top,
                    w: row_w,
                    h: piece,
                });
                top += piece;
            }
            x += row_w;
            width -= row_w;
        }
        remaining -= sum;
        start = end;
    }
    placed
}

/// One ring segment of a sunburst.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SunburstArc<'a> {
    pub node: &'a HierarchyNode,
    /// The top-level node the arc descends from.
    pub root: &'a HierarchyNode,
    pub depth: usize,
    /// Radians clockwise from twelve o'clock.
    pub start: f64,
    pub end: f64,
}

/// A sunburst's arcs, parents before their children.
pub(crate) fn sunburst(roots: &[HierarchyNode]) -> Vec<SunburstArc<'_>> {
    fn visit<'a>(
        nodes: &'a [HierarchyNode],
        depth: usize,
        start: f64,
        span: f64,
        sum: f64,
        root: Option<&'a HierarchyNode>,
        arcs: &mut Vec<SunburstArc<'a>>,
    ) {
        let mut at = start;
        for node in nodes {
            let sweep = span * node.value / sum;
            let root = root.unwrap_or(node);
            arcs.push(SunburstArc {
                node,
                root,
                depth,
                start: at,
                end: at + sweep,
            });
            visit(
                &node.children,
                depth + 1,
                at,
                sweep,
                node.value,
                Some(root),
                arcs,
            );
            at += sweep;
        }
    }
    let mut arcs = Vec::new();
    let total: f64 = roots.iter().map(|n| n.value).sum();
    if total > 0.0 {
        visit(roots, 0, 0.0, std::f64::consts::TAU, total, None, &mut arcs);
    }
    arcs
}

/// How a pie-of-pie chooses the points of its second plot (`c:splitType`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "pie-of-pie drawing (MACRO-8007) uses it next")
)]
pub(crate) enum OfPieSplit {
    /// Excel's automatic split: the last third.
    Auto,
    /// The last `n` points.
    Position(usize),
    /// Points below a value.
    Value(f64),
    /// Points below a percentage of the total.
    Percent(f64),
    /// The listed points (`c:custSplit`).
    Custom(Vec<usize>),
}

/// The points a pie-of-pie or bar-of-pie moves to its second plot.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "pie-of-pie drawing (MACRO-8007) uses it next")
)]
pub(crate) fn of_pie_second(values: &[Option<f64>], split: &OfPieSplit) -> Vec<usize> {
    let count = values.len();
    let v = |i: usize| values[i].unwrap_or(0.0);
    match split {
        OfPieSplit::Custom(points) => (0..count).filter(|i| points.contains(i)).collect(),
        OfPieSplit::Value(at) => (0..count).filter(|&i| v(i) < *at).collect(),
        OfPieSplit::Percent(at) => {
            let total: f64 = (0..count).map(|i| v(i).max(0.0)).sum();
            (0..count)
                .filter(|&i| total > 0.0 && v(i).max(0.0) / total * 100.0 < *at)
                .collect()
        }
        OfPieSplit::Auto | OfPieSplit::Position(_) => {
            let wanted = match split {
                OfPieSplit::Position(n) => *n,
                _ => ((count as f64 / 3.0).round() as usize).max(1),
            };
            let moved = wanted.min(count.saturating_sub(1));
            (count - moved..count).collect()
        }
    }
}

#[cfg(test)]
mod test;
