//! Deterministic checks over an edited deck, read through the same outline
//! `ReadPresentation` describes.

use pptx_engine::font::FontDb;
use pptx_engine::inspect::{DeckOutline, ShapeKindName, ShapeOutline, SlideOutline};
use pptx_engine::model::presentation::Presentation;
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod test;

/// How far a text body may run past its box before it counts as overflowing.
const OVERFLOW_TOLERANCE_PT: f32 = 1.0;

/// Relative tolerance for chart values.
const CHART_TOLERANCE: f64 = 1e-6;

/// A `chart_series` series name meaning the chart's only series, whatever it
/// is called.
const ANY_SERIES: &str = "*";

/// Which shape a check is about. Exactly one way of finding it is given.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ShapeRef {
    /// Placeholder role (`title`, `body`, `ctrTitle`, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// Shape name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Shape id (stable across edits).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u32>,
    /// The shape whose text contained this before the edit (found in the
    /// original deck, then followed by id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_was: Option<String>,
    /// The slide's only chart, whatever its name: for edits that may
    /// replace the chart instead of changing it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chart: bool,
    /// The slide's only table, whatever its name.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub table: bool,
}

/// What a text must be.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TextExpect {
    /// The whole text, paragraphs joined by `\n`, trimmed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equals: Option<String>,
    /// Text it must contain (case-insensitive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contains: Option<String>,
    /// Text it must not contain (case-insensitive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_contains: Option<String>,
}

/// A run property a check compares.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RunProp {
    /// Bold.
    Bold,
    /// Italic.
    Italic,
    /// Underlined.
    Underline,
    /// Size in points.
    Size,
    /// Color as RRGGBB.
    Color,
    /// Latin font name.
    Font,
}

/// One check. Slides are 1-based positions in the edited deck unless a field
/// says otherwise.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Check {
    /// A shape's text.
    Text {
        /// Slide.
        slide: usize,
        /// The shape.
        shape: ShapeRef,
        /// What the text must be.
        #[serde(flatten)]
        expect: TextExpect,
    },
    /// Text anywhere on a slide (every shape, table cell, and the notes).
    SlideText {
        /// Slide.
        slide: usize,
        /// What the slide's text must be.
        #[serde(flatten)]
        expect: TextExpect,
    },
    /// A run property of a shape's text.
    RunProp {
        /// Slide.
        slide: usize,
        /// The shape.
        shape: ShapeRef,
        /// The property.
        prop: RunProp,
        /// The expected value (bool, number, or string by `prop`).
        equals: serde_json::Value,
        /// Every run (default) or at least one.
        #[serde(default = "yes")]
        all_runs: bool,
    },
    /// The number of slides.
    SlideCount {
        /// Expected count.
        equals: usize,
    },
    /// The slides' titles in order (a prefix match per slide).
    SlideTitles {
        /// Expected titles, one per slide.
        equals: Vec<String>,
    },
    /// A slide's layout name.
    Layout {
        /// Slide.
        slide: usize,
        /// Layout name.
        equals: String,
    },
    /// A table cell's text.
    TableCell {
        /// Slide.
        slide: usize,
        /// The table.
        shape: ShapeRef,
        /// 0-based row.
        row: usize,
        /// 0-based column.
        col: usize,
        /// What the text must be.
        #[serde(flatten)]
        expect: TextExpect,
    },
    /// A chart's type.
    ChartType {
        /// Slide.
        slide: usize,
        /// The chart.
        shape: ShapeRef,
        /// Chart kind as the outline reports it (`bar`, `line`, `pie`, ...).
        equals: String,
    },
    /// A chart series' values.
    ChartSeries {
        /// Slide.
        slide: usize,
        /// The chart.
        shape: ShapeRef,
        /// Series name, or `*` for the chart's only series.
        series: String,
        /// Expected values.
        values: Vec<f64>,
        /// The categories the values belong to, in the same order. When
        /// given, order on the chart doesn't matter (a bar chart is often
        /// entered bottom-up), only which value each category has.
        #[serde(default)]
        categories: Vec<String>,
    },
    /// A slide's transition kind (`fade`, `push`, ...).
    Transition {
        /// Slide.
        slide: usize,
        /// Transition kind.
        equals: String,
    },
    /// Whether a slide is hidden in the slide show.
    Hidden {
        /// Slide.
        slide: usize,
        /// Expected.
        equals: bool,
    },
    /// A slide's speaker notes.
    Notes {
        /// Slide.
        slide: usize,
        /// What the notes must be.
        #[serde(flatten)]
        expect: TextExpect,
    },
    /// Every original slide is still in the deck, and none that had text was
    /// emptied, whatever else changed.
    SlidesPreserved {},
    /// The deck has between `min` and `max` slides.
    SlideCountRange {
        /// Fewest.
        min: usize,
        /// Most.
        max: usize,
    },
    /// No two shapes that show content (text, picture, chart, table,
    /// SmartArt) newly overlap; a shape without text behind text (a card, a
    /// bar) is fine. All slides when `slides` is empty.
    NoOverlap {
        /// 1-based slides in the edited deck.
        #[serde(default)]
        slides: Vec<usize>,
    },
    /// Text is readable against what is behind it: in each text shape's box
    /// on the rendered slide, the lightest and darkest pixels differ by at
    /// least `min_ratio` (WCAG contrast; 3 is the large-text minimum). Text
    /// as light as its background shows as a uniform box and fails. Shapes
    /// that already failed before the edit are not counted.
    Contrast {
        /// 1-based slides in the edited deck; all when empty.
        #[serde(default)]
        slides: Vec<usize>,
        /// Least contrast ratio.
        #[serde(default = "large_text_contrast")]
        min_ratio: f32,
    },
    /// Slides show the slide number and footer through Header & Footer
    /// (their placeholders), as setHeaderFooter sets them.
    HeaderFooter {
        /// 1-based slides in the edited deck; all when empty.
        #[serde(default)]
        slides: Vec<usize>,
        /// Each must show its slide number.
        #[serde(default)]
        slide_number: bool,
        /// Each must show a footer containing this (ignoring case).
        #[serde(default)]
        footer: Option<String>,
    },
    /// No slide number or footer drawn by hand: no text shape outside the
    /// slide number, date and footer placeholders whose text is only the
    /// slide's own number (`3`, `Slide 3`, `3 / 5` on slide 3) or contains
    /// `footer` (ignoring case).
    NoDrawnChrome {
        /// 1-based slides in the edited deck; all when empty.
        #[serde(default)]
        slides: Vec<usize>,
        /// The footer text the request asked for.
        #[serde(default)]
        footer: Option<String>,
    },
    /// A slide still has at least this many charts.
    Charts {
        /// Slide.
        slide: usize,
        /// Fewest charts.
        at_least: usize,
    },
    /// The model's final reply contains one of these (ignoring case): for a
    /// request it should explain instead of carrying out.
    Reply {
        /// Acceptable phrases.
        contains_any: Vec<String>,
    },
    /// Nothing changed outside the listed slides (1-based positions in the
    /// original deck), and no slide was added or removed unless allowed.
    Unchanged {
        /// Slides that may change.
        #[serde(default)]
        except_slides: Vec<usize>,
        /// Slides may be added.
        #[serde(default)]
        allow_new_slides: bool,
    },
    /// No text on these slides runs past its box, unless it already did.
    NoOverflow {
        /// Slides (all when empty).
        #[serde(default)]
        slides: Vec<usize>,
    },
    /// Every shape that shows content (text, picture, chart, table) on these
    /// slides lies inside the slide, unless it did not before. Decoration
    /// may bleed off the edge, as designs often do.
    InsideSlide {
        /// Slides (all when empty).
        #[serde(default)]
        slides: Vec<usize>,
    },
}

fn yes() -> bool {
    true
}

fn large_text_contrast() -> f32 {
    3.0
}

/// The outcome of one check.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct CheckResult {
    /// The check's kind.
    pub kind: String,
    /// Whether it passed.
    pub passed: bool,
    /// What was found, for a failure.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

/// A deck opened for checking.
pub struct Deck {
    pres: Presentation,
    outline: DeckOutline,
}

impl Deck {
    /// Opens `bytes`; fails when the engine cannot read the package.
    pub fn open(bytes: &[u8]) -> Result<Self, String> {
        let mut pres = Presentation::open(bytes.to_vec()).map_err(|e| e.to_string())?;
        let outline = pres.outline().map_err(|e| e.to_string())?;
        Ok(Self { pres, outline })
    }

    /// The outline.
    pub fn outline(&self) -> &DeckOutline {
        &self.outline
    }

    fn slide(&self, number: usize) -> Result<&SlideOutline, String> {
        number
            .checked_sub(1)
            .and_then(|i| self.outline.slides.get(i))
            .ok_or_else(|| {
                format!(
                    "slide {number} does not exist ({} slides)",
                    self.outline.slides.len()
                )
            })
    }
}

/// Runs `checks` against the edited deck (`after`) with the original
/// (`before`) for references to the deck before the edit, and the model's
/// final reply for `reply` checks.
pub fn evaluate(
    checks: &[Check],
    before: &Deck,
    after: &mut Deck,
    reply: Option<&str>,
) -> Vec<CheckResult> {
    checks
        .iter()
        .map(|check| {
            let outcome = match check {
                Check::Reply { contains_any } => reply_contains(reply, contains_any),
                _ => run(check, before, after),
            };
            CheckResult {
                kind: kind_name(check).to_owned(),
                passed: outcome.is_ok(),
                detail: outcome.err().unwrap_or_default(),
            }
        })
        .collect()
}

fn kind_name(check: &Check) -> &'static str {
    match check {
        Check::Text { .. } => "text",
        Check::SlideText { .. } => "slide_text",
        Check::RunProp { .. } => "run_prop",
        Check::SlideCount { .. } => "slide_count",
        Check::SlideTitles { .. } => "slide_titles",
        Check::Layout { .. } => "layout",
        Check::TableCell { .. } => "table_cell",
        Check::ChartType { .. } => "chart_type",
        Check::ChartSeries { .. } => "chart_series",
        Check::Notes { .. } => "notes",
        Check::Transition { .. } => "transition",
        Check::Hidden { .. } => "hidden",
        Check::Unchanged { .. } => "unchanged",
        Check::NoOverflow { .. } => "no_overflow",
        Check::InsideSlide { .. } => "inside_slide",
        Check::SlidesPreserved { .. } => "slides_preserved",
        Check::SlideCountRange { .. } => "slide_count_range",
        Check::NoOverlap { .. } => "no_overlap",
        Check::Contrast { .. } => "contrast",
        Check::Charts { .. } => "charts",
        Check::HeaderFooter { .. } => "header_footer",
        Check::NoDrawnChrome { .. } => "no_drawn_chrome",
        Check::Reply { .. } => "reply",
    }
}

fn run(check: &Check, before: &Deck, after: &mut Deck) -> Result<(), String> {
    match check {
        Check::Text {
            slide,
            shape,
            expect,
        } => {
            let s = find_shape(before, after.slide(*slide)?, shape)?;
            matches_text(&shape_text(s), expect)
        }
        Check::SlideText { slide, expect } => {
            let s = after.slide(*slide)?;
            let mut text: Vec<String> = all_shapes(&s.shapes).map(full_text).collect();
            text.extend(s.notes.clone());
            matches_text(&text.join("\n"), expect)
        }
        Check::RunProp {
            slide,
            shape,
            prop,
            equals,
            all_runs,
        } => {
            let id = find_shape(before, after.slide(*slide)?, shape)?.id;
            run_prop(after, *slide - 1, id, *prop, equals, *all_runs)
        }
        Check::SlideCount { equals } => {
            let n = after.outline.slides.len();
            expect_eq(n, *equals, "slides")
        }
        Check::SlideTitles { equals } => {
            let titles: Vec<String> = after
                .outline
                .slides
                .iter()
                .map(|s| s.title.clone().unwrap_or_default())
                .collect();
            let ok = titles.len() == equals.len()
                && titles
                    .iter()
                    .zip(equals)
                    .all(|(t, want)| t.trim().to_lowercase().starts_with(&want.to_lowercase()));
            ok.then_some(())
                .ok_or_else(|| format!("titles are {titles:?}, expected {equals:?}"))
        }
        Check::Layout { slide, equals } => {
            let layout = &after.slide(*slide)?.layout;
            (layout == equals)
                .then_some(())
                .ok_or_else(|| format!("layout is {layout:?}, expected {equals:?}"))
        }
        Check::TableCell {
            slide,
            shape,
            row,
            col,
            expect,
        } => {
            let s = find_shape(before, after.slide(*slide)?, shape)?;
            let table = s
                .table
                .as_ref()
                .ok_or_else(|| format!("shape {} is not a table", s.id))?;
            let text = table
                .rows
                .get(*row)
                .and_then(|r| r.get(*col))
                .ok_or_else(|| format!("cell ({row}, {col}) is outside the table"))?;
            matches_text(text, expect)
        }
        Check::ChartType {
            slide,
            shape,
            equals,
        } => {
            let chart = chart_of(find_shape(before, after.slide(*slide)?, shape)?)?;
            (&chart.kind == equals)
                .then_some(())
                .ok_or_else(|| format!("chart is {:?}, expected {equals:?}", chart.kind))
        }
        Check::ChartSeries {
            slide,
            shape,
            series,
            values,
            categories,
        } => {
            let chart = chart_of(find_shape(before, after.slide(*slide)?, shape)?)?;
            let found = match series.as_str() {
                ANY_SERIES => match chart.series.as_slice() {
                    [only] => only,
                    all => return Err(format!("{} series, expected one", all.len())),
                },
                name => chart
                    .series
                    .iter()
                    .find(|s| s.name.trim().eq_ignore_ascii_case(name.trim()))
                    .ok_or_else(|| format!("no series {name:?}"))?,
            };
            let close = |v: Option<f64>, want: f64| {
                v.is_some_and(|v| (v - want).abs() <= CHART_TOLERANCE * want.abs().max(1.0))
            };
            if !categories.is_empty() && categories.len() != values.len() {
                return Err(format!(
                    "the case gives {} categories for {} values",
                    categories.len(),
                    values.len()
                ));
            }
            let ok = found.values.len() == values.len()
                && if categories.is_empty() {
                    found
                        .values
                        .iter()
                        .zip(values)
                        .all(|(v, want)| close(*v, *want))
                } else {
                    categories.iter().zip(values).all(|(category, want)| {
                        chart
                            .categories
                            .iter()
                            .position(|c| c.trim().eq_ignore_ascii_case(category.trim()))
                            .and_then(|i| found.values.get(i))
                            .is_some_and(|v| close(*v, *want))
                    })
                };
            ok.then_some(())
                .ok_or_else(|| format!("{series} is {:?}, expected {values:?}", found.values))
        }
        Check::Transition { slide, equals } => {
            let kind = after
                .slide(*slide)?
                .transition
                .as_ref()
                .map(|t| t.kind.clone());
            (kind.as_deref() == Some(equals.as_str()))
                .then_some(())
                .ok_or_else(|| format!("transition is {kind:?}, expected {equals:?}"))
        }
        Check::Hidden { slide, equals } => {
            let hidden = after.slide(*slide)?.hidden;
            expect_eq(hidden, *equals, "hidden")
        }
        Check::Notes { slide, expect } => {
            let notes = after.slide(*slide)?.notes.clone().unwrap_or_default();
            matches_text(&notes, expect)
        }
        Check::Unchanged {
            except_slides,
            allow_new_slides,
        } => unchanged(before, after, except_slides, *allow_new_slides),
        Check::NoOverflow { slides } => no_overflow(before, after, slides),
        Check::InsideSlide { slides } => inside_slide(before, after, slides),
        Check::SlidesPreserved {} => slides_preserved(before, after),
        Check::SlideCountRange { min, max } => {
            let n = after.outline.slides.len();
            (*min..=*max)
                .contains(&n)
                .then_some(())
                .ok_or_else(|| format!("{n} slides, expected {min} to {max}"))
        }
        Check::NoOverlap { slides } => no_overlap(before, after, slides),
        Check::Contrast { slides, min_ratio } => contrast(before, after, slides, *min_ratio),
        Check::Charts { slide, at_least } => {
            let n = all_shapes(&after.slide(*slide)?.shapes)
                .filter(|s| s.kind == ShapeKindName::Chart)
                .count();
            (n >= *at_least).then_some(()).ok_or_else(|| {
                format!("slide {slide} has {n} charts, expected at least {at_least}")
            })
        }
        Check::Reply { contains_any } => reply_contains(None, contains_any),
        Check::HeaderFooter {
            slides,
            slide_number,
            footer,
        } => header_footer(after, slides, *slide_number, footer.as_deref()),
        Check::NoDrawnChrome { slides, footer } => {
            no_drawn_chrome(after, slides, footer.as_deref())
        }
    }
}

fn header_footer(
    after: &Deck,
    slides: &[usize],
    slide_number: bool,
    footer: Option<&str>,
) -> Result<(), String> {
    let mut problems = Vec::new();
    for number in slide_numbers(after, slides) {
        let shown = after.slide(number)?.header_footer.as_ref();
        if slide_number && !shown.is_some_and(|h| h.slide_number) {
            problems.push(format!("slide {number} shows no slide number"));
        }
        if let Some(wanted) = footer {
            let text = shown
                .filter(|h| h.footer)
                .and_then(|h| h.footer_text.as_deref());
            if !text.is_some_and(|t| t.to_lowercase().contains(&wanted.to_lowercase())) {
                problems.push(format!(
                    "slide {number} footer is {text:?}, expected {wanted:?}"
                ));
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

fn no_drawn_chrome(after: &Deck, slides: &[usize], footer: Option<&str>) -> Result<(), String> {
    let mut problems = Vec::new();
    for number in slide_numbers(after, slides) {
        for s in all_shapes(&after.slide(number)?.shapes).filter(|s| !is_chrome(s)) {
            let text = shape_text(s);
            let drawn_footer =
                footer.is_some_and(|f| text.to_lowercase().contains(&f.to_lowercase()));
            // A number that isn't the slide's own (a step badge) is content.
            if drawn_footer || page_number(&text) == Some(number) {
                problems.push(format!(
                    "slide {number} shape {} draws {:?} by hand",
                    s.id,
                    text.trim()
                ));
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

/// The slide number `text` shows when it is only a page number: `3`,
/// `Slide 3`, `Page 3`, `3 / 5`, `3 of 5`.
pub(crate) fn page_number(text: &str) -> Option<usize> {
    let lower = text.trim().to_lowercase();
    let rest = lower
        .strip_prefix("slide")
        .or_else(|| lower.strip_prefix("page"))
        .unwrap_or(&lower)
        .trim();
    let parts: Vec<&str> = rest
        .split(['/', '|'])
        .flat_map(|p| p.split(" of "))
        .map(str::trim)
        .collect();
    if parts.len() > 2
        || !parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    parts.first()?.parse().ok()
}

fn reply_contains(reply: Option<&str>, phrases: &[String]) -> Result<(), String> {
    let reply = reply.ok_or("no reply recorded")?.to_lowercase();
    phrases
        .iter()
        .any(|p| reply.contains(&p.to_lowercase()))
        .then_some(())
        .ok_or_else(|| format!("the reply says none of {phrases:?}: {reply:?}"))
}

fn slides_preserved(before: &Deck, after: &Deck) -> Result<(), String> {
    let text = |slide: &SlideOutline| {
        all_shapes(&slide.shapes)
            .map(full_text)
            .collect::<String>()
            .trim()
            .to_owned()
    };
    for (index, original) in before.outline.slides.iter().enumerate() {
        let number = index + 1;
        let now = after
            .outline
            .slides
            .iter()
            .find(|s| s.id == original.id)
            .ok_or_else(|| format!("slide {number} was deleted"))?;
        if !text(original).is_empty() && text(now).is_empty() {
            return Err(format!("slide {number} was emptied"));
        }
    }
    Ok(())
}

fn expect_eq<T: PartialEq + std::fmt::Debug>(got: T, want: T, what: &str) -> Result<(), String> {
    (got == want)
        .then_some(())
        .ok_or_else(|| format!("{got:?} {what}, expected {want:?}"))
}

/// Shapes, depth first (group children after their group).
fn all_shapes(shapes: &[ShapeOutline]) -> Box<dyn Iterator<Item = &ShapeOutline> + '_> {
    Box::new(
        shapes
            .iter()
            .flat_map(|s| std::iter::once(s).chain(all_shapes(&s.children))),
    )
}

fn shape_text(s: &ShapeOutline) -> String {
    s.paragraphs
        .iter()
        .map(|p| p.text.replace('\u{b}', "\n"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A shape's text, with a table's cells.
fn full_text(s: &ShapeOutline) -> String {
    let mut text = shape_text(s);
    if let Some(t) = &s.table {
        for row in &t.rows {
            text.push('\n');
            text.push_str(&row.join("\t"));
        }
    }
    text
}

fn matches_text(text: &str, expect: &TextExpect) -> Result<(), String> {
    let lower = text.to_lowercase();
    if let Some(want) = &expect.equals
        && text.trim() != want.trim()
    {
        return Err(format!("text is {text:?}, expected {want:?}"));
    }
    if let Some(want) = &expect.contains
        && !lower.contains(&want.to_lowercase())
    {
        return Err(format!("text {text:?} does not contain {want:?}"));
    }
    if let Some(bad) = &expect.not_contains
        && lower.contains(&bad.to_lowercase())
    {
        return Err(format!("text {text:?} contains {bad:?}"));
    }
    Ok(())
}

/// The shape `r` names on `slide` of the edited deck.
fn find_shape<'a>(
    before: &Deck,
    slide: &'a SlideOutline,
    r: &ShapeRef,
) -> Result<&'a ShapeOutline, String> {
    let id = match &r.text_was {
        Some(text) => {
            let needle = text.to_lowercase();
            let was = before
                .outline
                .slides
                .iter()
                .flat_map(|s| all_shapes(&s.shapes))
                .find(|s| full_text(s).to_lowercase().contains(&needle))
                .ok_or_else(|| format!("no shape contained {text:?} before the edit"))?;
            Some(was.id)
        }
        None => r.id,
    };
    let only = match (r.chart, r.table) {
        (true, _) => Some((ShapeKindName::Chart, "chart")),
        (_, true) => Some((ShapeKindName::Table, "table")),
        _ => None,
    };
    if let Some((kind, noun)) = only {
        let mut found = all_shapes(&slide.shapes).filter(|s| s.kind == kind);
        return match (found.next(), found.next()) {
            (Some(shape), None) => Ok(shape),
            (None, _) => Err(format!("slide {} has no {noun}", slide.index + 1)),
            (Some(_), Some(_)) => Err(format!(
                "slide {} has more than one {noun}",
                slide.index + 1
            )),
        };
    }
    all_shapes(&slide.shapes)
        .find(|s| match (&r.placeholder, &r.name, id) {
            (Some(role), _, _) => s.placeholder.as_deref() == Some(role.as_str()),
            (_, Some(name), _) => &s.name == name,
            (_, _, Some(id)) => s.id == id,
            _ => false,
        })
        .ok_or_else(|| format!("slide {} has no shape matching {r:?}", slide.index + 1))
}

fn chart_of(s: &ShapeOutline) -> Result<&pptx_engine::inspect::ChartOutline, String> {
    s.chart
        .as_ref()
        .ok_or_else(|| format!("shape {} is not a chart", s.id))
}

fn run_prop(
    after: &mut Deck,
    index: usize,
    shape: u32,
    prop: RunProp,
    want: &serde_json::Value,
    all_runs: bool,
) -> Result<(), String> {
    let layout = after
        .pres
        .text_layout(index, shape, None, FontDb::global())
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("shape {shape} holds no text"))?;
    let values: Vec<serde_json::Value> = layout
        .styles
        .iter()
        .flat_map(|p| &p.runs)
        .filter(|r| r.end > r.start)
        .map(|r| match prop {
            RunProp::Bold => serde_json::json!(r.bold),
            RunProp::Italic => serde_json::json!(r.italic),
            RunProp::Underline => serde_json::json!(r.underline),
            RunProp::Size => serde_json::json!(r.size),
            RunProp::Color => serde_json::json!(
                r.color
                    .as_deref()
                    .map(|c| c.trim_start_matches('#').to_uppercase())
            ),
            RunProp::Font => serde_json::json!(r.font),
        })
        .collect();
    let want = match (prop, want) {
        (RunProp::Color, serde_json::Value::String(s)) => {
            serde_json::json!(s.trim_start_matches('#').to_uppercase())
        }
        _ => want.clone(),
    };
    let same = |v: &serde_json::Value| match (v.as_f64(), want.as_f64()) {
        (Some(a), Some(b)) => (a - b).abs() < 0.01,
        _ => *v == want,
    };
    let ok = !values.is_empty()
        && if all_runs {
            values.iter().all(same)
        } else {
            values.iter().any(same)
        };
    ok.then_some(())
        .ok_or_else(|| format!("{prop:?} of runs is {values:?}, expected {want}"))
}

/// A slide's outline without its position (and the slide-number field that
/// follows it), for comparing across edits.
fn comparable(s: &SlideOutline) -> SlideOutline {
    fn strip(shapes: &[ShapeOutline]) -> Vec<ShapeOutline> {
        shapes
            .iter()
            .map(|sh| ShapeOutline {
                paragraphs: if sh.placeholder.as_deref() == Some("sldNum") {
                    Vec::new()
                } else {
                    sh.paragraphs.clone()
                },
                children: strip(&sh.children),
                ..sh.clone()
            })
            .collect()
    }
    SlideOutline {
        index: 0,
        shapes: strip(&s.shapes),
        ..s.clone()
    }
}

fn unchanged(before: &Deck, after: &Deck, except: &[usize], allow_new: bool) -> Result<(), String> {
    let mut problems = Vec::new();
    for (i, old) in before.outline.slides.iter().enumerate() {
        if except.contains(&(i + 1)) {
            continue;
        }
        match after.outline.slides.iter().find(|s| s.id == old.id) {
            None => problems.push(format!("slide {} was removed", i + 1)),
            Some(new) if comparable(new) != comparable(old) => {
                problems.push(format!("slide {} changed", i + 1));
            }
            Some(_) => {}
        }
    }
    if !allow_new {
        let added = after
            .outline
            .slides
            .iter()
            .filter(|s| !before.outline.slides.iter().any(|o| o.id == s.id))
            .count();
        if added > 0 {
            problems.push(format!("{added} slides were added"));
        }
    }
    let order = |d: &Deck| -> Vec<u32> {
        d.outline
            .slides
            .iter()
            .filter(|s| {
                before
                    .outline
                    .slides
                    .iter()
                    .position(|o| o.id == s.id)
                    .is_some_and(|i| !except.contains(&(i + 1)))
            })
            .map(|s| s.id)
            .collect()
    };
    if order(before) != order(after) {
        problems.push("untouched slides were reordered".to_owned());
    }
    if before.outline.theme_colors != after.outline.theme_colors
        || before.outline.theme_fonts != after.outline.theme_fonts
    {
        problems.push("the theme changed".to_owned());
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

fn slide_numbers(d: &Deck, slides: &[usize]) -> Vec<usize> {
    if slides.is_empty() {
        (1..=d.outline.slides.len()).collect()
    } else {
        slides.to_vec()
    }
}

/// Ids of the text shapes on slide `number` whose text runs past their box.
fn overflowing(d: &mut Deck, number: usize) -> Result<Vec<u32>, String> {
    let slide = d.slide(number)?;
    let ids: Vec<u32> = all_shapes(&slide.shapes)
        .filter(|s| {
            s.text_editable && s.kind != ShapeKindName::Table && !shape_text(s).trim().is_empty()
        })
        .map(|s| s.id)
        .collect();
    let mut over = Vec::new();
    for id in ids {
        let Some(layout) = d
            .pres
            .text_layout(number - 1, id, None, FontDb::global())
            .map_err(|e| e.to_string())?
        else {
            continue;
        };
        let bottom = layout.lines.iter().map(|l| l.bottom).fold(0.0f32, f32::max);
        if bottom > layout.size[1] + OVERFLOW_TOLERANCE_PT {
            over.push(id);
        }
    }
    Ok(over)
}

fn no_overflow(before: &Deck, after: &mut Deck, slides: &[usize]) -> Result<(), String> {
    let mut before = Deck {
        pres: before.pres.clone(),
        outline: before.outline.clone(),
    };
    let mut problems = Vec::new();
    for number in slide_numbers(after, slides) {
        let id = after.slide(number)?.id;
        let already: Vec<u32> = match before.outline.slides.iter().position(|s| s.id == id) {
            Some(i) => overflowing(&mut before, i + 1)?,
            None => Vec::new(),
        };
        for shape in overflowing(after, number)? {
            if !already.contains(&shape) {
                problems.push(format!("slide {number} shape {shape} overflows"));
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

fn outside(d: &Deck, slide: &SlideOutline) -> Vec<u32> {
    let (w, h) = (d.outline.width, d.outline.height);
    slide
        .shapes
        .iter()
        .filter(|s| shows_content(s))
        .filter(|s| !(s.x >= -0.5 && s.y >= -0.5 && s.x + s.w <= w + 0.5 && s.y + s.h <= h + 0.5))
        .map(|s| s.id)
        .collect()
}

fn inside_slide(before: &Deck, after: &Deck, slides: &[usize]) -> Result<(), String> {
    let mut problems = Vec::new();
    for number in slide_numbers(after, slides) {
        let slide = after.slide(number)?;
        let already = before
            .outline
            .slides
            .iter()
            .find(|s| s.id == slide.id)
            .map(|s| outside(before, s))
            .unwrap_or_default();
        for id in outside(after, slide) {
            if !already.contains(&id) {
                problems.push(format!("slide {number} shape {id} lies outside the slide"));
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

/// Overlap (points, along both axes) past which two shapes count as
/// overlapping, so touching edges don't.
const OVERLAP_TOLERANCE_PT: f32 = 2.0;

/// A shape that shows something a viewer reads.
fn shows_content(s: &ShapeOutline) -> bool {
    match s.kind {
        ShapeKindName::Picture
        | ShapeKindName::Chart
        | ShapeKindName::Table
        | ShapeKindName::Diagram
        | ShapeKindName::Object => true,
        ShapeKindName::Group => false,
        _ => !shape_text(s).trim().is_empty(),
    }
}

/// A box in slide points: left, top, right, bottom.
type Rect = [f32; 4];

/// Where a shape shows something on the slide: for unfilled text, the laid
/// out text itself (a title box is often far taller than its line); else the
/// shape's box.
fn visible_rect(d: &mut Deck, number: usize, s: &ShapeOutline) -> Result<Rect, String> {
    if s.fill.is_some() {
        return Ok([s.x, s.y, s.x + s.w, s.y + s.h]);
    }
    ink_rect(d, number, s)
}

/// Where a shape's text is laid out (the shape's box for a rotated shape, or
/// one with no text, such as a picture or chart).
fn ink_rect(d: &mut Deck, number: usize, s: &ShapeOutline) -> Result<Rect, String> {
    let bounds = [s.x, s.y, s.x + s.w, s.y + s.h];
    if s.rotation != 0.0 || shape_text(s).trim().is_empty() {
        return Ok(bounds);
    }
    let Some(layout) = d
        .pres
        .text_layout(number - 1, s.id, None, FontDb::global())
        .map_err(|e| e.to_string())?
    else {
        return Ok(bounds);
    };
    let [a, b, c, dd, e, f] = layout.transform.map(|v| v as f32);
    let mut rect = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for line in layout.lines.iter().filter(|l| l.stops.len() > 1) {
        for stop in [&line.stops[0], &line.stops[line.stops.len() - 1]] {
            for y in [line.top, line.bottom] {
                let (px, py) = (a * stop.x + c * y + e, b * stop.x + dd * y + f);
                rect = [
                    rect[0].min(px),
                    rect[1].min(py),
                    rect[2].max(px),
                    rect[3].max(py),
                ];
            }
        }
    }
    Ok(if rect[0] <= rect[2] { rect } else { bounds })
}

/// Whether two boxes overlap past the tolerance along both axes.
fn intersect(a: &Rect, b: &Rect) -> bool {
    let dx = a[2].min(b[2]) - a[0].max(b[0]);
    let dy = a[3].min(b[3]) - a[1].max(b[1]);
    dx > OVERLAP_TOLERANCE_PT && dy > OVERLAP_TOLERANCE_PT
}

/// A content shape for the overlap check.
struct Placed {
    id: u32,
    /// The shape's box.
    bounds: Rect,
    /// Where its text (or picture, chart...) shows.
    ink: Rect,
    /// It hides what is behind its box: a fill, or a picture, chart, table.
    opaque: bool,
}

/// Pairs of content shapes on a slide that overlap, by id: their text (or
/// other content) runs into each other's, or the upper one's opaque box
/// covers the lower one's text. A numbered badge on a card, clear of the
/// card's text, is fine.
fn overlapping(d: &mut Deck, number: usize) -> Result<Vec<(u32, u32)>, String> {
    let slide = d.slide(number)?.clone();
    let mut shapes = Vec::new();
    for s in all_shapes(&slide.shapes).filter(|s| !s.hidden && shows_content(s) && !is_chrome(s)) {
        shapes.push(Placed {
            id: s.id,
            bounds: [s.x, s.y, s.x + s.w, s.y + s.h],
            ink: ink_rect(d, number, s)?,
            opaque: s.fill.is_some() || shape_text(s).trim().is_empty(),
        });
    }
    let mut pairs = Vec::new();
    // Back to front: `upper` is drawn over `lower`.
    for (i, lower) in shapes.iter().enumerate() {
        for upper in &shapes[i + 1..] {
            if intersect(&lower.ink, &upper.ink)
                || (upper.opaque && intersect(&upper.bounds, &lower.ink))
            {
                pairs.push((lower.id.min(upper.id), lower.id.max(upper.id)));
            }
        }
    }
    Ok(pairs)
}

fn no_overlap(before: &Deck, after: &mut Deck, slides: &[usize]) -> Result<(), String> {
    let mut before = Deck {
        pres: before.pres.clone(),
        outline: before.outline.clone(),
    };
    let mut problems = Vec::new();
    for number in slide_numbers(after, slides) {
        let id = after.slide(number)?.id;
        let already = match before.outline.slides.iter().position(|s| s.id == id) {
            Some(i) => overlapping(&mut before, i + 1)?,
            None => Vec::new(),
        };
        for (a, b) in overlapping(after, number)? {
            if !already.contains(&(a, b)) {
                problems.push(format!("slide {number}: shapes {a} and {b} overlap"));
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

/// Placeholders the theme places and styles itself (slide number, date,
/// footer): the overlap and contrast checks leave them to the template.
const SLIDE_CHROME: &[&str] = &["sldNum", "dt", "ftr"];

/// A slide number, date or footer placeholder.
fn is_chrome(s: &ShapeOutline) -> bool {
    s.placeholder
        .as_deref()
        .is_some_and(|p| SLIDE_CHROME.contains(&p))
}

/// Width slides are rendered at for the contrast check, in pixels.
const CONTRAST_WIDTH: u32 = 960;

/// WCAG relative luminance of an sRGB pixel (straight alpha, over white).
fn luminance(rgba: &[u8]) -> f32 {
    let alpha = f32::from(rgba[3]) / 255.0;
    let channel = |c: u8| {
        let v = (f32::from(c) / 255.0) * alpha + (1.0 - alpha);
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(rgba[0]) + 0.7152 * channel(rgba[1]) + 0.0722 * channel(rgba[2])
}

/// The contrast ratio of each text shape's box on slide `number`, by id.
fn text_contrast(d: &mut Deck, number: usize) -> Result<Vec<(u32, f32)>, String> {
    let slide = d.slide(number)?.clone();
    let raster = d
        .pres
        .render_slide(number - 1, CONTRAST_WIDTH, FontDb::global())
        .map_err(|e| format!("rendering slide {number}: {e}"))?;
    let rgba = raster.to_straight_rgba();
    let scale = raster.width as f32 / d.outline.width;
    let mut ratios = Vec::new();
    for s in all_shapes(&slide.shapes).filter(|s| {
        !s.hidden
            && s.kind != ShapeKindName::Table
            && s.rotation == 0.0
            && !shape_text(s).trim().is_empty()
            && !is_chrome(s)
    }) {
        let [left, top, right, bottom] = visible_rect(d, number, s)?;
        let px = |v: f32, limit: u32| ((v * scale).round().max(0.0) as u32).min(limit);
        let (x0, x1) = (px(left, raster.width), px(right, raster.width));
        let (y0, y1) = (px(top, raster.height), px(bottom, raster.height));
        let mut lum: Vec<f32> = (y0..y1)
            .flat_map(|y| {
                (x0..x1).map(move |x| (y as usize * raster.width as usize + x as usize) * 4)
            })
            .filter_map(|i| rgba.get(i..i + 4).map(luminance))
            .collect();
        if lum.len() < 16 {
            continue;
        }
        lum.sort_by(f32::total_cmp);
        let pick = |q: f32| lum[((lum.len() - 1) as f32 * q) as usize];
        // Over the laid-out text, the darkest and lightest pixels are the
        // text and its background, or the other way round; trim the stray
        // ones.
        let (dark, light) = (pick(0.01), pick(0.99));
        ratios.push((s.id, (light + 0.05) / (dark + 0.05)));
    }
    Ok(ratios)
}

fn contrast(
    before: &Deck,
    after: &mut Deck,
    slides: &[usize],
    min_ratio: f32,
) -> Result<(), String> {
    let mut before = Deck {
        pres: before.pres.clone(),
        outline: before.outline.clone(),
    };
    let mut problems = Vec::new();
    for number in slide_numbers(after, slides) {
        let id = after.slide(number)?.id;
        let already: Vec<u32> = match before.outline.slides.iter().position(|s| s.id == id) {
            Some(i) => text_contrast(&mut before, i + 1)?
                .into_iter()
                .filter(|(_, r)| *r < min_ratio)
                .map(|(id, _)| id)
                .collect(),
            None => Vec::new(),
        };
        for (shape, ratio) in text_contrast(after, number)? {
            if ratio < min_ratio && !already.contains(&shape) {
                problems.push(format!(
                    "slide {number} shape {shape}: contrast {ratio:.1}, expected {min_ratio}"
                ));
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}
