//! `pptx_corpus bench`: times what the editor does with a deck, per deck:
//! open, outline, the first slide at stage size, the thumbnail strip, a text
//! edit with the re-render it causes, and save. Each step runs `--runs`
//! times on a fresh open; the median is reported.

use super::corpus::{self, Deck};
use pptx_engine::edit::{EditOp, TextPos};
use pptx_engine::font::FontDb;
use pptx_engine::inspect::ShapeKindName;
use pptx_engine::{Editor, Presentation};
use std::path::PathBuf;
use std::time::Instant;

/// Options of `pptx_corpus bench`.
#[derive(clap::Args)]
pub struct Args {
    /// Corpus directory (default: the crate's tests/corpus).
    #[arg(long)]
    corpus: Option<PathBuf>,
    /// Only decks whose corpus path contains one of these strings.
    #[arg(long, value_delimiter = ',')]
    only: Vec<String>,
    /// More decks to time, outside the corpus.
    #[arg(long)]
    extra: Vec<PathBuf>,
    /// Runs per deck (the median is reported).
    #[arg(long, default_value_t = 5)]
    runs: usize,
    /// Stage width in pixels (the editor's slide at a 2× device pixel ratio).
    #[arg(long, default_value_t = 1920)]
    stage: u32,
    /// Thumbnail width in pixels (150 CSS pixels at 2×).
    #[arg(long, default_value_t = 300)]
    thumbnail: u32,
    /// Write the results as JSON here.
    #[arg(long)]
    out: Option<PathBuf>,
    /// Also time every slide at stage size and list the slowest.
    #[arg(long)]
    slides: bool,
}

/// Milliseconds of each step for one deck (medians over the runs).
#[derive(serde::Serialize, Clone, Default)]
struct Timing {
    deck: String,
    bytes: usize,
    slides: usize,
    open: f64,
    outline: f64,
    first_slide: f64,
    thumbnails: f64,
    /// `None` when the first slide has no text to edit; in the totals, the sum
    /// over the decks that have one (`edited`).
    edit: Option<f64>,
    save: f64,
    /// The whole first-paint path: open, outline, first slide (the median of
    /// each run's sum).
    first_paint: f64,
    /// Decks whose edit was timed (1 or 0 for a deck).
    edited: usize,
    error: Option<String>,
}

#[derive(serde::Serialize)]
struct SlideTiming {
    deck: String,
    slide: usize,
    ms: f64,
}

#[derive(serde::Serialize)]
struct Report {
    stage: u32,
    thumbnail: u32,
    runs: usize,
    decks: Vec<Timing>,
    totals: Timing,
    slowest_slides: Vec<SlideTiming>,
}

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

/// A table cell: one decimal, or `-` for a step that didn't run.
fn cell(v: Option<f64>) -> String {
    v.map_or_else(|| "-".to_owned(), |v| format!("{v:.1}"))
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// The first top-level shape with editable, non-empty text on slide `index`.
fn text_target(pres: &mut Presentation, index: usize) -> Option<u32> {
    let outline = pres.slide_outline(index).ok()?;
    outline
        .shapes
        .iter()
        .filter(|s| s.text_editable && matches!(s.kind, ShapeKindName::Text | ShapeKindName::Shape))
        .find(|s| s.paragraphs.first().is_some_and(|p| !p.text.is_empty()))
        .map(|s| s.id)
}

/// One timed pass over a deck: each step's milliseconds.
struct Pass {
    open: f64,
    outline: f64,
    first: f64,
    thumbnails: f64,
    /// `None` when there was no text to edit.
    edit: Option<f64>,
    save: f64,
}

fn pass(bytes: &[u8], args: &Args, fonts: &FontDb) -> Result<Pass, Box<dyn std::error::Error>> {
    let t = Instant::now();
    let mut pres = Presentation::open(bytes.to_vec())?;
    let open = ms(t);
    let t = Instant::now();
    pres.outline_with_fonts(fonts)?;
    let outline = ms(t);
    let count = pres.slides().len();
    let t = Instant::now();
    if count > 0 {
        pres.render_slide(0, args.stage, fonts)?;
    }
    let first = ms(t);
    let t = Instant::now();
    for i in 0..count {
        pres.render_slide(i, args.thumbnail, fonts)?;
    }
    let thumbnails = ms(t);
    let target = if count > 0 {
        text_target(&mut pres, 0)
    } else {
        None
    };
    let slide = pres.slides().first().map(|s| s.id);
    let mut ed = Editor::new(pres);
    let mut edit = None;
    if let (Some(shape), Some(slide)) = (target, slide) {
        let t = Instant::now();
        ed.apply(
            &[EditOp::InsertText {
                slide,
                shape,
                cell: None,
                at: TextPos {
                    paragraph: 0,
                    offset: 0,
                },
                text: "x".into(),
            }],
            Some("typing"),
            fonts,
        )?;
        ed.presentation_mut().render_slide(0, args.stage, fonts)?;
        ed.presentation_mut()
            .render_slide(0, args.thumbnail, fonts)?;
        edit = Some(ms(t));
    }
    let t = Instant::now();
    ed.save()?;
    let save = ms(t);
    Ok(Pass {
        open,
        outline,
        first,
        thumbnails,
        edit,
        save,
    })
}

fn time(name: String, bytes: &[u8], args: &Args, fonts: &FontDb) -> Timing {
    let mut out = Timing {
        deck: name,
        bytes: bytes.len(),
        ..Timing::default()
    };
    let mut passes = Vec::new();
    for _ in 0..args.runs.max(1) {
        match pass(bytes, args, fonts) {
            Ok(p) => passes.push(p),
            Err(e) => {
                out.error = Some(e.to_string());
                return out;
            }
        }
    }
    let median_of = |step: fn(&Pass) -> f64| median(passes.iter().map(step).collect());
    let edits: Vec<f64> = passes.iter().filter_map(|p| p.edit).collect();
    out.slides = Presentation::open(bytes.to_vec()).map_or(0, |p| p.slides().len());
    out.open = median_of(|p| p.open);
    out.outline = median_of(|p| p.outline);
    out.first_slide = median_of(|p| p.first);
    out.thumbnails = median_of(|p| p.thumbnails);
    out.edited = usize::from(!edits.is_empty());
    out.edit = (!edits.is_empty()).then(|| median(edits));
    out.save = median_of(|p| p.save);
    out.first_paint = median_of(|p| p.open + p.outline + p.first);
    out
}

/// Each slide at stage size, rendered on a fresh open (outside the timer) so
/// no sample reuses another's presentation state.
fn slide_times(name: &str, bytes: &[u8], args: &Args, fonts: &FontDb) -> Vec<SlideTiming> {
    let Ok(count) = Presentation::open(bytes.to_vec()).map(|p| p.slides().len()) else {
        return Vec::new();
    };
    (0..count)
        .map(|i| {
            let runs: Vec<f64> = (0..args.runs.max(1))
                .filter_map(|_| {
                    let mut pres = Presentation::open(bytes.to_vec()).ok()?;
                    let t = Instant::now();
                    let _ = pres.render_slide(i, args.stage, fonts);
                    Some(ms(t))
                })
                .collect();
            SlideTiming {
                deck: name.to_owned(),
                slide: i + 1,
                ms: median(runs),
            }
        })
        .collect()
}

pub fn run(args: &Args) -> Result<bool, Box<dyn std::error::Error>> {
    let root = args.corpus.clone().unwrap_or_else(corpus::default_corpus);
    let mut decks: Vec<(String, Vec<u8>)> = Vec::new();
    for Deck { path, .. } in corpus::discover(&root, &args.only)? {
        let bytes = std::fs::read(&path)?;
        if corpus::is_lfs_pointer(&bytes) {
            continue;
        }
        let name = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .display()
            .to_string();
        decks.push((name, bytes));
    }
    for path in &args.extra {
        decks.push((path.display().to_string(), std::fs::read(path)?));
    }
    let fonts = FontDb::global();
    // Warm the font database and code paths once, untimed.
    if let Some((_, bytes)) = decks.first() {
        let _ = pass(bytes, args, fonts);
    }
    println!(
        "{:<58} {:>6} {:>8} {:>8} {:>8} {:>9} {:>8} {:>8} {:>9}",
        "deck (ms)", "slides", "open", "outline", "first", "thumbs", "edit", "save", "1st paint"
    );
    let mut timings = Vec::new();
    let mut slowest = Vec::new();
    for (name, bytes) in &decks {
        let t = time(name.clone(), bytes, args, fonts);
        match &t.error {
            Some(e) => println!("{name:<58} error: {e}"),
            None => println!(
                "{:<58} {:>6} {:>8.1} {:>8.1} {:>8.1} {:>9.1} {:>8} {:>8.1} {:>9.1}",
                name,
                t.slides,
                t.open,
                t.outline,
                t.first_slide,
                t.thumbnails,
                cell(t.edit),
                t.save,
                t.first_paint
            ),
        }
        timings.push(t);
        if args.slides {
            slowest.extend(slide_times(name, bytes, args, fonts));
        }
    }
    let ok: Vec<&Timing> = timings.iter().filter(|t| t.error.is_none()).collect();
    let sum = |f: fn(&Timing) -> f64| ok.iter().map(|t| f(t)).sum::<f64>();
    let totals = Timing {
        deck: format!("total ({} decks)", ok.len()),
        bytes: ok.iter().map(|t| t.bytes).sum(),
        slides: ok.iter().map(|t| t.slides).sum(),
        open: sum(|t| t.open),
        outline: sum(|t| t.outline),
        first_slide: sum(|t| t.first_slide),
        thumbnails: sum(|t| t.thumbnails),
        edit: Some(ok.iter().filter_map(|t| t.edit).sum()),
        save: sum(|t| t.save),
        first_paint: sum(|t| t.first_paint),
        edited: ok.iter().map(|t| t.edited).sum(),
        error: None,
    };
    println!(
        "{:<58} {:>6} {:>8.1} {:>8.1} {:>8.1} {:>9.1} {:>8} {:>8.1} {:>9.1}",
        totals.deck,
        totals.slides,
        totals.open,
        totals.outline,
        totals.first_slide,
        totals.thumbnails,
        cell(totals.edit),
        totals.save,
        totals.first_paint
    );
    println!(
        "edit timed on {} of {} decks (the others have no text on slide 1)",
        totals.edited,
        ok.len()
    );
    slowest.sort_by(|a, b| b.ms.total_cmp(&a.ms));
    slowest.truncate(25);
    if args.slides {
        println!("\nslowest slides at {} px:", args.stage);
        for s in &slowest {
            println!("{:>9.1} ms  {} #{}", s.ms, s.deck, s.slide);
        }
    }
    if let Some(out) = &args.out {
        let report = Report {
            stage: args.stage,
            thumbnail: args.thumbnail,
            runs: args.runs,
            decks: timings.clone(),
            totals,
            slowest_slides: slowest,
        };
        std::fs::write(out, serde_json::to_string_pretty(&report)?)?;
    }
    Ok(timings.iter().all(|t| t.error.is_none()))
}
