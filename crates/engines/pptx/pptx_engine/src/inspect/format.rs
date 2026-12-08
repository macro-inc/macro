//! The effective formatting the Format panes show: a shape's fill kind,
//! outline and text box, and a slide's background, resolved through the
//! slide, layout, master and theme (style references included) exactly as
//! the renderer draws them, in the terms `setFill`, `setLine`, `formatBody`
//! and `setBackground` take.

use super::FillKind;
use serde::Serialize;

use crate::model::fill::{Fill, GradientKind, LineEndKind, LineProps, preset_dash};
use crate::model::presentation::SlideContext;
use crate::model::shape::background_fill;
use crate::model::text::{Align, Autofit, BodyProps, ParaProps, Spacing};
use crate::xml::Ns;

/// Dash presets as `setLine` names them.
const DASHES: [&str; 11] = [
    "solid",
    "dot",
    "dash",
    "lgDash",
    "dashDot",
    "lgDashDot",
    "lgDashDotDot",
    "sysDash",
    "sysDot",
    "sysDashDot",
    "sysDashDotDot",
];

/// What kind of paint a fill is: `none`, `solid`, `gradient`, `pattern`,
/// `picture`, or `group` (the enclosing group's fill).
pub fn fill_kind(fill: &Fill) -> &'static str {
    match fill {
        Fill::None => "none",
        Fill::Solid(_) => "solid",
        Fill::Gradient(_) => "gradient",
        Fill::Pattern { .. } => "pattern",
        Fill::Image(_) => "picture",
        Fill::Group => "group",
    }
}

/// `#RRGGBB` of a solid or pattern fill, or of a gradient's first stop.
pub fn fill_color(fill: &Fill) -> Option<String> {
    let c = fill.representative_color()?;
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some(format!("#{:02X}{:02X}{:02X}", ch(c.r), ch(c.g), ch(c.b)))
}

/// The opacity of a solid fill below 1 (`setFill`'s `alpha`), or `None`
/// for an opaque or non-solid fill.
pub fn fill_alpha(fill: &Fill) -> Option<f32> {
    match fill {
        Fill::Solid(c) if c.a < 1.0 => Some(c.a.clamp(0.0, 1.0)),
        _ => None,
    }
}

/// A gradient fill's stops and direction, in the terms `setFill` takes.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct GradientOutline {
    /// `#RRGGBB` of each stop, in order.
    pub colors: Vec<String>,
    /// Degrees of a linear gradient; `None` for a path (radial) gradient.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub angle: Option<f32>,
}

/// The outline of a gradient fill, or `None` for any other fill.
pub fn gradient_outline(fill: &Fill) -> Option<GradientOutline> {
    let Fill::Gradient(g) = fill else {
        return None;
    };
    Some(GradientOutline {
        colors: g
            .stops
            .iter()
            .filter_map(|stop| fill_color(&Fill::Solid(stop.color)))
            .collect(),
        angle: match g.kind {
            GradientKind::Linear { angle, .. } => Some(angle),
            GradientKind::Path { .. } => None,
        },
    })
}

/// A shape's effective outline.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct LineOutline {
    /// The outline paints nothing (`setLine` with `none`).
    pub none: bool,
    /// Paint kind, as for fills.
    pub kind: FillKind,
    /// `#RRGGBB` of a solid outline (a gradient's first stop, a pattern's
    /// foreground).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Width in points.
    pub width: f32,
    /// Dash preset (`solid`, `sysDot`, `dash`...), or `custom`.
    pub dash: &'static str,
    /// Start arrowhead: `none`, `triangle`, `stealth`, `diamond`, `oval`, `arrow`.
    pub head: &'static str,
    /// End arrowhead, as `head`.
    pub tail: &'static str,
}

fn end_name(kind: Option<LineEndKind>) -> &'static str {
    match kind {
        None | Some(LineEndKind::None) => "none",
        Some(LineEndKind::Triangle) => "triangle",
        Some(LineEndKind::Stealth) => "stealth",
        Some(LineEndKind::Diamond) => "diamond",
        Some(LineEndKind::Oval) => "oval",
        Some(LineEndKind::Arrow) => "arrow",
    }
}

fn dash_name(dash: &Option<Vec<f32>>) -> &'static str {
    match dash {
        None => "solid",
        Some(pattern) => DASHES
            .iter()
            .find(|name| preset_dash(name).as_ref() == Some(pattern))
            .copied()
            .unwrap_or("custom"),
    }
}

/// The outline of resolved line properties.
pub fn line_outline(line: &LineProps) -> LineOutline {
    let fill = line.fill.clone().unwrap_or(Fill::None);
    LineOutline {
        none: fill.is_none(),
        kind: FillKind::from_name(fill_kind(&fill)),
        color: fill_color(&fill),
        // As the renderer draws it: unset or 0 is PowerPoint's 0.75 pt.
        width: line.width.filter(|w| *w > 0.0).unwrap_or(0.75),
        dash: dash_name(line.dash.as_ref().unwrap_or(&None)),
        head: end_name(line.head.as_ref().map(|e| e.kind)),
        tail: end_name(line.tail.as_ref().map(|e| e.kind)),
    }
}

/// A shape's effective text box settings.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct BodyOutline {
    /// Vertical alignment: `top`, `middle`, or `bottom`.
    pub anchor: &'static str,
    /// Margins `[left, top, right, bottom]` (points).
    pub insets: [f32; 4],
    /// Lines wrap at the box width.
    pub wrap: bool,
    /// Number of text columns.
    pub columns: u32,
    /// `none`, `shrink` (shrink text on overflow), or `resize` (resize shape
    /// to fit text).
    pub autofit: &'static str,
}

/// The outline of resolved body properties.
pub fn body_outline(body: &BodyProps) -> BodyOutline {
    BodyOutline {
        anchor: super::anchor_name(body.anchor),
        insets: body.insets,
        wrap: body.wrap,
        columns: body.num_col.max(1),
        autofit: match body.autofit {
            Autofit::None => "none",
            Autofit::Normal { .. } => "shrink",
            Autofit::Shape => "resize",
        },
    }
}

/// A paragraph's effective format, in the units the editor's paragraph
/// commands take.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ParagraphFormatOutline {
    /// `left`, `center`, `right`, `justify`, or `distributed`.
    pub align: &'static str,
    /// Indent before text (points).
    pub margin_left: f32,
    /// First-line indent relative to `margin_left` (points; negative hangs).
    pub indent: f32,
    /// Space before, in points (absent when given as a percent of the text).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_before: Option<f32>,
    /// Space after, in points (absent when given as a percent of the text).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_after: Option<f32>,
    /// Line spacing as a multiple of single (absent when exact points).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_spacing: Option<f32>,
    /// Exact line spacing in points (absent when a multiple).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_spacing_points: Option<f32>,
}

fn points(spacing: Spacing) -> Option<f32> {
    match spacing {
        Spacing::Points(p) => Some(p),
        Spacing::Percent(_) => None,
    }
}

/// The outline of resolved paragraph properties.
pub fn paragraph_format(props: &ParaProps) -> ParagraphFormatOutline {
    ParagraphFormatOutline {
        align: match props.align {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
            Align::Justify => "justify",
            Align::Distributed => "distributed",
        },
        margin_left: props.mar_l,
        indent: props.indent,
        space_before: points(props.space_before),
        space_after: points(props.space_after),
        line_spacing: match props.line_spacing {
            Spacing::Percent(f) => Some(f),
            Spacing::Points(_) => None,
        },
        line_spacing_points: points(props.line_spacing),
    }
}

/// A slide's effective background.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct BackgroundOutline {
    /// Paint kind, as for fills.
    pub kind: FillKind,
    /// `#RRGGBB` of a solid background (a gradient's first stop, a pattern's
    /// foreground).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Opacity of a translucent solid background.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alpha: Option<f32>,
    /// Stops and direction of a gradient background.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gradient: Option<GradientOutline>,
    /// The slide sets its own background (else it follows its layout).
    pub own: bool,
}

/// The background `ctx`'s slide shows.
pub fn background_outline(ctx: &SlideContext) -> BackgroundOutline {
    let fill = background_fill(ctx);
    let doc = &ctx.slide.doc;
    BackgroundOutline {
        kind: FillKind::from_name(fill_kind(&fill)),
        color: fill_color(&fill),
        alpha: fill_alpha(&fill),
        gradient: gradient_outline(&fill),
        own: doc.path(doc.root(), Ns::P, &["cSld", "bg"]).is_some(),
    }
}

#[cfg(test)]
mod test;
