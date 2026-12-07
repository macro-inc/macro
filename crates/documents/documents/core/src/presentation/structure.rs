//! A presentation as structured data for programs: layouts and their
//! placeholders, each slide's shapes with the ids edit operations take, and
//! their text, tables and charts. A curated, stable subset of the engine's
//! outline (`describe` shows the rest as text).

use super::PresentationError;
use pptx_engine::inspect::{
    ChartOutline, DeckOutline, HeaderFooterOutline, ShapeKindName, ShapeOutline, SlideOutline,
};
use serde::Serialize;

/// Largest structure one read returns, as serialized JSON bytes; a read of
/// more slides is refused with the slide ranges to read instead.
pub const MAX_STRUCTURE_BYTES: usize = 60_000;

/// A presentation's layouts, theme and slides.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PresentationStructure {
    /// The document version read; edits planned on this read can require it.
    pub version: i64,
    /// Slides in the deck (`slides` holds only those asked for).
    pub slide_count: u32,
    /// Slide width, in points.
    pub width: f32,
    /// Slide height, in points.
    pub height: f32,
    /// Layouts new slides can use, with the placeholders each provides.
    pub layouts: Vec<LayoutStructure>,
    /// The theme's colors and fonts.
    pub theme: ThemeStructure,
    /// The slides asked for (every slide by default), in deck order.
    pub slides: Vec<SlideStructure>,
}

/// A slide layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LayoutStructure {
    /// Layout id; edit operations take it as a slide id to edit the layout.
    pub id: u32,
    /// Name, as `addSlide` and `setSlideLayout` take it.
    pub name: String,
    /// Layout type (`title`, `obj`, `twoObj`, `titleOnly`, `blank`, `cust`...).
    pub kind: String,
    /// Placeholder types it provides, in z-order (`title`, `body`, `obj`,
    /// `pic`, `chart`, `tbl`, `dt`, `ftr`, `sldNum`...).
    pub placeholders: Vec<String>,
    /// Ids of the slides that use it.
    pub slide_ids: Vec<u32>,
}

/// A theme's colors and fonts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ThemeStructure {
    /// Color slots (`dk1`, `lt1`, `accent1`...) and their `#RRGGBB` values.
    pub colors: Vec<ThemeColorStructure>,
    /// Heading typeface.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading_font: Option<String>,
    /// Body typeface.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_font: Option<String>,
}

/// One theme color.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ThemeColorStructure {
    /// Slot name (`accent1`).
    pub name: String,
    /// `#RRGGBB`.
    pub value: String,
}

/// One slide.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct SlideStructure {
    /// 1-based position in the deck.
    pub number: u32,
    /// Stable slide id: what edit operations take as `slide`.
    pub id: u32,
    /// Layout name.
    pub layout: String,
    /// Layout id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout_id: Option<u32>,
    /// Hidden from slideshows.
    pub hidden: bool,
    /// Title placeholder text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Speaker notes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// The slide number, date and footer it shows (`setHeaderFooter` sets them).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header_footer: Option<HeaderFooterStructure>,
    /// Shapes in z-order (back to front).
    pub shapes: Vec<ShapeStructure>,
}

/// What a slide shows of Header & Footer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct HeaderFooterStructure {
    /// Shows the slide number.
    pub slide_number: bool,
    /// Shows a date.
    pub date: bool,
    /// Shows a footer.
    pub footer: bool,
    /// The footer's text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footer_text: Option<String>,
}

/// What kind of object a shape is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub enum ShapeKind {
    /// A text box or placeholder.
    Text,
    /// A drawn shape, which may hold text.
    Shape,
    /// A line or connector.
    Connector,
    /// A picture.
    Picture,
    /// A table.
    Table,
    /// A chart.
    Chart,
    /// SmartArt.
    Diagram,
    /// An embedded object.
    Object,
    /// A group of shapes (`children`).
    Group,
    /// Anything else.
    Other,
}

/// A shape on a slide.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ShapeStructure {
    /// Shape id, unique within the slide: what edit operations take as `shape`.
    pub id: u32,
    /// Shape name.
    pub name: String,
    /// What it is.
    pub kind: ShapeKind,
    /// The layout placeholder it fills, when it is a placeholder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<PlaceholderStructure>,
    /// Left edge, in points.
    pub x: f32,
    /// Top edge, in points.
    pub y: f32,
    /// Width, in points.
    pub w: f32,
    /// Height, in points.
    pub h: f32,
    /// Clockwise rotation, in degrees.
    pub rotation: f32,
    /// Hidden on the slide.
    pub hidden: bool,
    /// Alternative text, when set.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub alt_text: String,
    /// Its text, by paragraph (empty when it has none).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub paragraphs: Vec<ParagraphStructure>,
    /// Cell text, for a table.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table: Option<TableStructure>,
    /// Type and data, for a chart.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chart: Option<ChartStructure>,
    /// The shapes of a group.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schema", schema(no_recursion))]
    pub children: Vec<ShapeStructure>,
}

/// The layout placeholder a shape fills.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlaceholderStructure {
    /// Placeholder type (`title`, `ctrTitle`, `subTitle`, `body`, `obj`...).
    pub kind: String,
    /// Placeholder index, which matches it to its layout's placeholder.
    pub index: u32,
}

/// One paragraph of text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ParagraphStructure {
    /// The text; `\u000b` marks a line break.
    pub text: String,
    /// Outline level, 0 to 8.
    pub level: u8,
}

/// A table's cell text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct TableStructure {
    /// Cell text by row; cells covered by a merged cell are empty.
    pub rows: Vec<Vec<String>>,
}

/// A chart's type and cached data.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ChartStructure {
    /// `bar`, `column`, `line`, `pie`, `doughnut`, `area`, `scatter`,
    /// `radar`, `bubble`, `stock`, `surface` or `other`.
    pub kind: String,
    /// Title, when one is shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Category labels.
    pub categories: Vec<String>,
    /// Series in plot order.
    pub series: Vec<ChartSeriesStructure>,
    /// Whether `setChartData` can rewrite it.
    pub editable: bool,
}

/// One chart series.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ChartSeriesStructure {
    /// Series name.
    pub name: String,
    /// One value per category; `null` for a blank.
    pub values: Vec<Option<f64>>,
}

/// The structure of `slides` (1-based, every slide when `None`) of `deck`,
/// read at `version`. Refuses a read over [`MAX_STRUCTURE_BYTES`] with the
/// slide ranges that fit, unless it asks for a single slide.
pub fn structure(
    deck: &DeckOutline,
    version: i64,
    slides: Option<&[usize]>,
) -> Result<PresentationStructure, PresentationError> {
    let slide_count = deck.slides.len();
    if let Some(&bad) = slides
        .unwrap_or_default()
        .iter()
        .find(|&&n| n == 0 || n > slide_count)
    {
        return Err(PresentationError::NoSuchSlide {
            slide: bad,
            slide_count,
        });
    }
    let wanted: Vec<SlideStructure> = deck
        .slides
        .iter()
        .filter(|s| slides.is_none_or(|wanted| wanted.contains(&(s.index + 1))))
        .map(slide)
        .collect();
    let read = PresentationStructure {
        version,
        slide_count: count(slide_count),
        width: deck.width,
        height: deck.height,
        layouts: layouts(deck),
        theme: theme(deck),
        slides: wanted,
    };
    if read.slides.len() > 1 && serialized_len(&read) > MAX_STRUCTURE_BYTES {
        return Err(PresentationError::StructureTooLarge {
            ranges: fitting_ranges(&read),
        });
    }
    Ok(read)
}

fn serialized_len<T: Serialize>(value: &T) -> usize {
    serde_json::to_vec(value).map_or(usize::MAX, |bytes| bytes.len())
}

/// Consecutive runs of the read's slides, each small enough to read at once
/// next to the deck-level fields, as `1-12`, `13`, `14-20`.
fn fitting_ranges(read: &PresentationStructure) -> Vec<String> {
    let header = serialized_len(&PresentationStructure {
        slides: Vec::new(),
        ..read.clone()
    });
    let budget = MAX_STRUCTURE_BYTES.saturating_sub(header);
    let mut ranges = Vec::new();
    let mut run: Option<(u32, u32)> = None;
    let mut used = 0;
    for slide in &read.slides {
        let size = serialized_len(slide) + 1;
        match run {
            Some((first, last)) if last + 1 == slide.number && used + size <= budget => {
                run = Some((first, slide.number));
                used += size;
            }
            _ => {
                if let Some(done) = run {
                    ranges.push(range_text(done));
                }
                run = Some((slide.number, slide.number));
                used = size;
            }
        }
    }
    ranges.extend(run.map(range_text));
    ranges
}

fn range_text((first, last): (u32, u32)) -> String {
    if first == last {
        first.to_string()
    } else {
        format!("{first}-{last}")
    }
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn layouts(deck: &DeckOutline) -> Vec<LayoutStructure> {
    deck.masters
        .iter()
        .flat_map(|master| &master.layouts)
        .map(|layout| LayoutStructure {
            id: layout.id,
            name: layout.name.clone(),
            kind: layout.kind.clone(),
            placeholders: layout.placeholders.clone(),
            slide_ids: layout.slide_ids.clone(),
        })
        .collect()
}

fn theme(deck: &DeckOutline) -> ThemeStructure {
    ThemeStructure {
        colors: deck
            .theme_colors
            .iter()
            .map(|(name, value)| ThemeColorStructure {
                name: name.clone(),
                value: value.clone(),
            })
            .collect(),
        heading_font: deck.theme_fonts.as_ref().map(|fonts| fonts.major.clone()),
        body_font: deck.theme_fonts.as_ref().map(|fonts| fonts.minor.clone()),
    }
}

fn slide(s: &SlideOutline) -> SlideStructure {
    SlideStructure {
        number: count(s.index + 1),
        id: s.id,
        layout: s.layout.clone(),
        layout_id: s.layout_id,
        hidden: s.hidden,
        title: s.title.clone(),
        notes: s.notes.clone(),
        header_footer: s.header_footer.as_ref().map(header_footer),
        shapes: s.shapes.iter().map(shape).collect(),
    }
}

fn header_footer(hf: &HeaderFooterOutline) -> HeaderFooterStructure {
    HeaderFooterStructure {
        slide_number: hf.slide_number,
        date: hf.date,
        footer: hf.footer,
        footer_text: hf.footer_text.clone(),
    }
}

fn shape(s: &ShapeOutline) -> ShapeStructure {
    ShapeStructure {
        id: s.id,
        name: s.name.clone(),
        kind: kind(s.kind),
        placeholder: s.placeholder.as_ref().map(|kind| PlaceholderStructure {
            kind: kind.clone(),
            index: s.placeholder_index.unwrap_or(0),
        }),
        x: s.x,
        y: s.y,
        w: s.w,
        h: s.h,
        rotation: s.rotation,
        hidden: s.hidden,
        alt_text: s.alt_text.clone(),
        paragraphs: s
            .paragraphs
            .iter()
            .map(|p| ParagraphStructure {
                text: p.text.clone(),
                level: p.level,
            })
            .collect(),
        table: s.table.as_ref().map(|t| TableStructure {
            rows: t.rows.clone(),
        }),
        chart: s.chart.as_ref().map(chart),
        children: s.children.iter().map(shape).collect(),
    }
}

fn kind(kind: ShapeKindName) -> ShapeKind {
    match kind {
        ShapeKindName::Text => ShapeKind::Text,
        ShapeKindName::Shape => ShapeKind::Shape,
        ShapeKindName::Connector => ShapeKind::Connector,
        ShapeKindName::Picture => ShapeKind::Picture,
        ShapeKindName::Table => ShapeKind::Table,
        ShapeKindName::Chart => ShapeKind::Chart,
        ShapeKindName::Diagram => ShapeKind::Diagram,
        ShapeKindName::Object => ShapeKind::Object,
        ShapeKindName::Group => ShapeKind::Group,
        ShapeKindName::Other => ShapeKind::Other,
    }
}

fn chart(c: &ChartOutline) -> ChartStructure {
    ChartStructure {
        kind: c.kind.to_string(),
        title: c.title.clone(),
        categories: c.categories.clone(),
        series: c
            .series
            .iter()
            .map(|s| ChartSeriesStructure {
                name: s.name.clone(),
                values: s.values.clone(),
            })
            .collect(),
        editable: c.editable,
    }
}

#[cfg(test)]
mod test;
