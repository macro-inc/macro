//! Treemaps and sunbursts: Office 2016 charts of a category hierarchy, read
//! from a series' category levels and sizes (`statistics::hierarchy`). Each
//! top-level category takes the next automatic color, and everything under
//! it shares that color.

use super::canvas::Canvas;
use super::model::{ChartModel, GroupModel, LabelModel, ParentLabels, SeriesModel};
use super::statistics::{Area, HierarchyNode, hierarchy, squarify, sunburst as arcs};
use super::style::{Role, apply, resolve_line, solid_line};
use crate::model::fill::{Fill, Line};
use crate::path::{Path, Point, Rect};
use crate::render::label::{HAlign, LabelStyle};
use std::f64::consts::{FRAC_PI_2, TAU};

/// Width of the background-colored edge between tiles and arcs (points).
const EDGE_WIDTH: f32 = 0.75;
/// Space between a tile's edge and its text (points).
const PAD: f32 = 3.0;
/// Line height as a multiple of the text size.
const LINE: f32 = 1.2;
/// The empty middle of a sunburst, as a share of its radius.
const SUNBURST_HOLE: f32 = 0.2;

/// The category tree of a treemap or sunburst series: one path per point,
/// outermost level first, sized by the point's value.
pub(super) fn roots(s: &SeriesModel) -> Vec<HierarchyNode> {
    let (Some(cat), Some(val)) = (&s.cat, &s.val) else {
        return Vec::new();
    };
    let paths: Vec<Vec<String>> = (0..val.count.max(cat.count))
        .map(|i| {
            cat.outer
                .iter()
                .rev()
                .map(|level| level.get(i).cloned().flatten().unwrap_or_default())
                .chain(std::iter::once(cat.label(i).unwrap_or_default().to_owned()))
                .collect()
        })
        .collect();
    hierarchy(&paths, &val.nums)
}

/// The fill of everything under top-level category `root`.
pub(super) fn root_fill(m: &ChartModel, root: usize) -> Fill {
    Fill::Solid(m.palette.series(root))
}

/// What a tile or arc shows as its label.
struct Labels<'a> {
    model: Option<&'a LabelModel>,
    style: LabelStyle,
    format: String,
}

impl Labels<'_> {
    fn new<'a>(m: &ChartModel, s: &'a SeriesModel) -> Labels<'a> {
        let model = s.labels.as_ref().map(|l| &l.all);
        // Text sits on the colored tiles: background-colored unless set.
        let base = LabelStyle {
            color: m.palette.bg1,
            ..m.base_text(Role::Other)
        };
        let style = model.map_or(base.clone(), |l| apply(&l.text.props, &base));
        let format = model
            .and_then(|l| l.num_fmt.as_ref())
            .map(|f| f.code.clone())
            .or_else(|| s.val.as_ref().and_then(|v| v.format.clone()))
            .unwrap_or_else(|| "General".to_owned());
        Labels {
            model,
            style,
            format,
        }
    }

    /// The label lines of a leaf: its category name and value, as shown.
    fn of(&self, node: &HierarchyNode) -> Vec<String> {
        let Some(l) = self.model else {
            return Vec::new();
        };
        let mut lines = Vec::new();
        if l.show_cat.unwrap_or(false) {
            lines.push(node.name.clone());
        }
        if l.show_val.unwrap_or(false) {
            lines.push(super::numfmt::format(node.value, &self.format, false));
        }
        lines
    }

    fn height(&self, lines: usize) -> f32 {
        self.style.size * LINE * lines as f32
    }
}

/// Draws a treemap into `plot`: the top-level categories squarified, each
/// holding its children the same way, below a banner with its name.
pub(super) fn treemap(cv: &mut Canvas<'_>, m: &ChartModel, g: &GroupModel, plot: Rect) {
    let Some(s) = g.series.first() else { return };
    let roots = roots(s);
    let labels = Labels::new(m, s);
    let edge = resolve_line(Some(&solid_line(m.palette.bg1, EDGE_WIDTH)), None);
    let values: Vec<f64> = roots.iter().map(|n| n.value).collect();
    for (r, (node, area)) in roots
        .iter()
        .zip(squarify(&values, area_of(plot)))
        .enumerate()
    {
        let tiles = Tiles {
            fill: root_fill(m, r),
            edge: edge.as_ref(),
            labels: &labels,
            parents: g.parent_labels,
        };
        tiles.draw(cv, node, rect_of(area));
    }
}

struct Tiles<'a> {
    fill: Fill,
    edge: Option<&'a Line>,
    labels: &'a Labels<'a>,
    parents: ParentLabels,
}

impl Tiles<'_> {
    fn draw(&self, cv: &mut Canvas<'_>, node: &HierarchyNode, rect: Rect) {
        if node.children.is_empty() {
            cv.shape(&Path::rect(rect), Some(&self.fill), self.edge, rect);
            self.text(cv, &self.labels.of(node), rect);
            return;
        }
        let banner = self.labels.height(1) + 2.0 * PAD;
        let mut inner = rect;
        if self.parents == ParentLabels::Banner && rect.h > 2.0 * banner {
            let strip = Rect::from_xywh(rect.x, rect.y, rect.w, banner);
            cv.shape(&Path::rect(strip), Some(&self.fill), self.edge, strip);
            self.text(cv, std::slice::from_ref(&node.name), strip);
            inner = Rect::from_ltrb(rect.x, strip.bottom(), rect.right(), rect.bottom());
        }
        let values: Vec<f64> = node.children.iter().map(|n| n.value).collect();
        for (child, area) in node.children.iter().zip(squarify(&values, area_of(inner))) {
            self.draw(cv, child, rect_of(area));
        }
        if self.parents == ParentLabels::Overlapping {
            self.text(cv, std::slice::from_ref(&node.name), rect);
        }
    }

    /// Lines of text at the top left of `rect`, when they fit.
    fn text(&self, cv: &mut Canvas<'_>, lines: &[String], rect: Rect) {
        if lines.is_empty() || rect.h < self.labels.height(lines.len()) + 2.0 * PAD {
            return;
        }
        let style = &self.labels.style;
        cv.clipped(rect, |cv| {
            for (k, line) in lines.iter().enumerate() {
                let y = rect.y + PAD + self.labels.height(k) + self.labels.height(1) / 2.0;
                cv.text(line, style, rect.x + PAD, y, HAlign::Left);
            }
        });
    }
}

/// Draws a sunburst centered in `plot`: a ring per level, each category an
/// arc as wide as its share of its parent, clockwise from twelve o'clock.
pub(super) fn sunburst(cv: &mut Canvas<'_>, m: &ChartModel, g: &GroupModel, plot: Rect) {
    let Some(s) = g.series.first() else { return };
    let roots = roots(s);
    let arcs = arcs(&roots);
    let levels = arcs.iter().map(|a| a.depth + 1).max().unwrap_or(1);
    let labels = Labels::new(m, s);
    let edge = resolve_line(Some(&solid_line(m.palette.bg1, EDGE_WIDTH)), None);
    let c = Point::new(plot.x + plot.w / 2.0, plot.y + plot.h / 2.0);
    let radius = plot.w.min(plot.h) / 2.0;
    let hole = radius * SUNBURST_HOLE;
    let ring = (radius - hole) / levels as f32;
    for arc in &arcs {
        let r = roots
            .iter()
            .position(|n| std::ptr::eq(n, arc.root))
            .unwrap_or(0);
        let r_in = hole + ring * arc.depth as f32;
        let (a0, a1) = (arc.start - FRAC_PI_2, arc.end - FRAC_PI_2);
        let path = ring_sector(c, r_in, r_in + ring, a0, a1);
        let bounds = Rect::from_xywh(c.x - radius, c.y - radius, 2.0 * radius, 2.0 * radius);
        cv.shape(&path, Some(&root_fill(m, r)), edge.as_ref(), bounds);
        // A label at the middle of its arc, when it fits there.
        let lines = labels.of(arc.node);
        let mid = r_in + ring / 2.0;
        let room = (a1 - a0) as f32 * mid;
        let style = &labels.style;
        let widest = lines
            .iter()
            .map(|l| cv.measure(l, style))
            .fold(0.0f32, f32::max);
        if lines.is_empty() || widest > room.min(ring * 2.0) || labels.height(lines.len()) > ring {
            continue;
        }
        let a = (a0 + a1) / 2.0;
        let at = Point::new(c.x + mid * a.cos() as f32, c.y + mid * a.sin() as f32);
        let top = at.y - labels.height(lines.len()) / 2.0;
        for (k, line) in lines.iter().enumerate() {
            let y = top + labels.height(k) + labels.height(1) / 2.0;
            cv.text(line, style, at.x, y, HAlign::Center);
        }
    }
}

/// The part of a ring between radii `r_in` and `r_out` from angle `a0` to
/// `a1` (radians clockwise from three o'clock).
fn ring_sector(c: Point, r_in: f32, r_out: f32, a0: f64, a1: f64) -> Path {
    let at = |r: f32, a: f64| Point::new(c.x + r * a.cos() as f32, c.y + r * a.sin() as f32);
    let sweep = (a1 - a0).min(TAU);
    let mut p = Path::new();
    p.move_to(at(r_out, a0));
    p.arc(c.x, c.y, r_out, r_out, a0, sweep);
    if r_in > 0.0 {
        p.line_to(at(r_in, a0 + sweep));
        p.arc(c.x, c.y, r_in, r_in, a0 + sweep, -sweep);
    } else {
        p.line_to(c);
    }
    p.close();
    p
}

fn area_of(r: Rect) -> Area {
    Area {
        x: f64::from(r.x),
        y: f64::from(r.y),
        w: f64::from(r.w),
        h: f64::from(r.h),
    }
}

fn rect_of(a: Area) -> Rect {
    Rect::from_xywh(a.x as f32, a.y as f32, a.w as f32, a.h as f32)
}
