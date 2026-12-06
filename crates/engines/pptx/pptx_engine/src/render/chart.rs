//! Charts on slides: a graphic frame's chart part drawn in the slide's
//! theme, with its user shapes over it, clipped to the frame. The chart
//! itself is drawn by [`crate::chart`].

use super::build::Builder;
use super::scene::{Group, Node};
use crate::chart::{ChartPart, THEME_OVERRIDE_REL, draw_chart};
use crate::model::presentation::{PartRef, SlideContext};
use crate::model::shape::Shape;
use crate::path::{Affine, Path, Rect};
use crate::xml::Ns;

/// The chartEx part of an Office 2016 chart whose `mc:Fallback` shape
/// `shape` is (the `mc:Choice` holds a graphic frame of chartex content).
pub(crate) fn chart_ex_behind(shape: &Shape) -> Option<String> {
    let doc = &shape.part.doc;
    let fallback = doc.parent(shape.node)?;
    if !(doc.ns(fallback) == Ns::MC && doc.local(fallback) == "Fallback") {
        return None;
    }
    let ac = doc.parent(fallback)?;
    let choice = doc
        .children(ac)
        .find(|&c| doc.ns(c) == Ns::MC && doc.local(c) == "Choice")?;
    let frame = doc
        .children(choice)
        .find(|&c| doc.local(c) == "graphicFrame")?;
    let data = doc.path(frame, Ns::A, &["graphic", "graphicData"])?;
    if !doc
        .attr(data, "uri")
        .is_some_and(|u| u.ends_with("/chartex"))
    {
        return None;
    }
    let chart = doc.children(data).find(|&c| doc.local(c) == "chart")?;
    shape.part.target(doc.attr_ns(chart, Ns::R, "id")?)
}

/// The name of a chart's `themeOverride` part, if it has one.
pub(crate) fn theme_override_part(chart: &PartRef) -> Option<String> {
    chart
        .rels
        .iter()
        .find(|r| r.rel_type.ends_with(THEME_OVERRIDE_REL))
        .map(|r| chart.rels.resolve(r))
}

/// Appends the nodes of a chart filling `bbox` (frame-local) under `world`.
pub fn chart_nodes(
    b: &mut Builder<'_>,
    ctx: &SlideContext,
    chart: &PartRef,
    bbox: Rect,
    world: &Affine,
    out: &mut Vec<Node>,
) {
    if !(bbox.w > 1.0 && bbox.h > 1.0) {
        return;
    }
    let theme_override = theme_override_part(chart)
        .and_then(|name| b.loader.part(&name))
        .map(|p| p.doc);
    let part = ChartPart {
        doc: &chart.doc,
        rels: &chart.rels,
        theme: &ctx.theme,
        color_map: &ctx.color_map,
        theme_override: theme_override.as_ref(),
    };
    let Some(mut nodes) = draw_chart(&part, b.fonts, &mut *b.loader, bbox, world) else {
        return;
    };
    super::chart_user_shapes::user_shapes(b, ctx, chart, bbox, world, &mut nodes);
    if !nodes.is_empty() {
        let clip = Path::rect(bbox).transform(world);
        out.push(
            Group {
                children: nodes,
                opacity: 1.0,
                clip: Some(clip),
                effects: Vec::new(),
            }
            .into_node(),
        );
    }
}
