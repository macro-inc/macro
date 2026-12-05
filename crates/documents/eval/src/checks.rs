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
        /// Series name.
        series: String,
        /// Expected values.
        values: Vec<f64>,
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
    /// Every shape on these slides lies inside the slide, unless it did not before.
    InsideSlide {
        /// Slides (all when empty).
        #[serde(default)]
        slides: Vec<usize>,
    },
}

fn yes() -> bool {
    true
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
        Check::Charts { .. } => "charts",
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
        } => {
            let chart = chart_of(find_shape(before, after.slide(*slide)?, shape)?)?;
            let found = chart
                .series
                .iter()
                .find(|s| s.name.trim().eq_ignore_ascii_case(series.trim()))
                .ok_or_else(|| format!("no series {series:?}"))?;
            let ok = found.values.len() == values.len()
                && found.values.iter().zip(values).all(|(v, want)| {
                    v.is_some_and(|v| (v - want).abs() <= CHART_TOLERANCE * want.abs().max(1.0))
                });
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
        Check::Charts { slide, at_least } => {
            let n = all_shapes(&after.slide(*slide)?.shapes)
                .filter(|s| s.kind == ShapeKindName::Chart)
                .count();
            (n >= *at_least).then_some(()).ok_or_else(|| {
                format!("slide {slide} has {n} charts, expected at least {at_least}")
            })
        }
        Check::Reply { contains_any } => reply_contains(None, contains_any),
    }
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
    if r.chart {
        let mut charts = all_shapes(&slide.shapes).filter(|s| s.kind == ShapeKindName::Chart);
        return match (charts.next(), charts.next()) {
            (Some(chart), None) => Ok(chart),
            (None, _) => Err(format!("slide {} has no chart", slide.index + 1)),
            (Some(_), Some(_)) => Err(format!("slide {} has more than one chart", slide.index + 1)),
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
        .filter(|s| s.text_editable && s.kind != ShapeKindName::Table && !s.paragraphs.is_empty())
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
