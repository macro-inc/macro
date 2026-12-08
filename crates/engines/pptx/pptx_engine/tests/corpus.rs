//! Corpus regression test: every deck in `tests/corpus` opens, renders every
//! slide, and matches the render fingerprints recorded in
//! `tests/corpus/baseline.json`; saving without edits keeps every part's bytes.
//!
//! After a deliberate rendering change, record new fingerprints (and SSIM
//! against LibreOffice references) with `pptx_corpus score --update`; see the
//! corpus README. Decks still stored as Git LFS pointers are skipped.

use pptx_engine::Presentation;
use pptx_engine::collab::{Entries, Layout};
use pptx_engine::fidelity::corpus::{
    Baseline, Deck, FINGERPRINT_WIDTH, discover, fingerprint_changed, is_lfs_pointer,
};
use pptx_engine::fidelity::fingerprint;
use pptx_engine::font::FontDb;
use pptx_engine::opc::Package;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

fn default_corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus")
}

/// The bundled fonts, read from the crate's `fonts/` directory.
fn fonts() -> FontDb {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("the fonts directory")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"))
        })
        .collect();
    files.sort();
    let mut db = FontDb::new();
    for file in files {
        db.register(std::fs::read(file).expect("a font file"));
    }
    // As the bundled set does: Arial Narrow's synthetic stand-in.
    db.register_synthetic();
    db
}

/// Problems found in one deck (empty when it passes).
fn check(deck: &Deck, baseline: &Baseline, fonts: &FontDb) -> Result<Vec<String>, String> {
    let bytes = std::fs::read(&deck.path).map_err(|e| e.to_string())?;
    if is_lfs_pointer(&bytes) {
        return Err("Git LFS pointer (run `git lfs pull`)".into());
    }
    let mut problems = Vec::new();

    let original = Package::open(bytes.clone()).map_err(|e| e.to_string())?;
    let mut pres = Presentation::open(bytes).map_err(|e| e.to_string())?;
    let resaved =
        Package::open(pres.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    for name in original.part_names() {
        if original.read(name).ok() != resaved.read(name).ok() {
            problems.push(format!("no-op save changed {name}"));
        }
    }

    let expected = baseline.decks.get(&deck.key);
    let count = pres.slides().len();
    match expected {
        None => problems
            .push("not in baseline.json (record it with `pptx_corpus score --update`)".into()),
        Some(slides) if slides.len() != count => {
            problems.push(format!("{count} slides, baseline has {}", slides.len()));
        }
        Some(_) => {}
    }
    for index in 0..count {
        let raster = match pres.render_slide(index, FINGERPRINT_WIDTH, fonts) {
            Ok(r) => r,
            Err(e) => {
                problems.push(format!("slide {} failed to render: {e}", index + 1));
                continue;
            }
        };
        let Some(recorded) = expected.and_then(|s| s.get(index)) else {
            continue;
        };
        if !recorded.unstable && fingerprint_changed(&recorded.fingerprint, &fingerprint(&raster)) {
            problems.push(format!(
                "slide {} renders differently from the baseline",
                index + 1
            ));
        }
    }
    // Every slide outlines, animations included.
    for index in 0..count {
        if let Err(e) = pres.slide_outline(index) {
            problems.push(format!("slide {} failed to outline: {e}", index + 1));
        }
    }
    Ok(problems)
}

#[test]
fn corpus_matches_baseline() {
    let root = default_corpus();
    let baseline = Baseline::load(&root.join("baseline.json")).expect("baseline.json");
    assert_eq!(
        baseline.fingerprint_width, FINGERPRINT_WIDTH,
        "baseline fingerprints were taken at another width"
    );
    let decks = discover(&root, &[]).expect("the corpus directory");
    assert!(!decks.is_empty(), "no decks in {}", root.display());
    let fonts = fonts();

    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    let skipped = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(deck) = decks.get(next.fetch_add(1, Ordering::Relaxed)) {
                    match check(deck, &baseline, &fonts) {
                        Ok(problems) => failures
                            .lock()
                            .unwrap()
                            .extend(problems.into_iter().map(|p| format!("{}: {p}", deck.key))),
                        Err(reason) => skipped
                            .lock()
                            .unwrap()
                            .push(format!("{}: {reason}", deck.key)),
                    }
                }
            });
        }
    });

    let skipped = skipped.into_inner().unwrap();
    for s in &skipped {
        eprintln!("skipped {s}");
    }
    let unreadable: Vec<&String> = skipped.iter().filter(|s| !s.contains("LFS")).collect();
    let mut failures = failures.into_inner().unwrap();
    failures.extend(
        unreadable
            .into_iter()
            .map(|s| format!("{s} (could not be opened)")),
    );
    failures.sort();
    assert!(
        failures.is_empty(),
        "{} corpus problems:\n{}\n\nIf a rendering change is deliberate, run \
         `cargo run --release -p pptx_native_engine --features cli --bin pptx_corpus -- score --update` \
         (see tests/corpus/README.md).",
        failures.len(),
        failures.join("\n")
    );
    assert!(
        skipped.len() < decks.len(),
        "every deck was skipped; fetch the corpus with `git lfs pull`"
    );
}

/// Problems after a deck goes through the collaborative entries in both
/// layouts: a peer that opens the entries must render every slide as the
/// original does, owe no changes back, and save a valid package; and the
/// package saved from format 2 must be the one saved from format 1, byte
/// for byte (untouched text bodies are written back as read).
fn check_collab(deck: &Deck, fonts: &FontDb) -> Result<Vec<String>, String> {
    let bytes = std::fs::read(&deck.path).map_err(|e| e.to_string())?;
    if is_lfs_pointer(&bytes) {
        return Err("Git LFS pointer (run `git lfs pull`)".into());
    }
    let (mut problems, shapes) = check_collab_layout(&bytes, fonts, Layout::Shapes)?;
    let (text_problems, text) = check_collab_layout(&bytes, fonts, Layout::Text)?;
    problems.extend(text_problems.into_iter().map(|p| format!("format 2: {p}")));
    if shapes != text {
        problems.push("format 2 saves different bytes than format 1".into());
    }
    Ok(problems)
}

fn check_collab_layout(
    bytes: &[u8],
    fonts: &FontDb,
    layout: Layout,
) -> Result<(Vec<String>, Vec<u8>), String> {
    let mut original = Presentation::open(bytes.to_vec()).map_err(|e| e.to_string())?;
    original.enable_collab_with(1, layout);
    let changes = original.collab_changes().map_err(|e| e.to_string())?;
    let entries = Entries::from_changes(&changes).map_err(|e| e.to_string())?;
    let mut peer =
        Presentation::from_entries(entries, 2).map_err(|e| format!("opening the entries: {e}"))?;
    let mut problems = Vec::new();
    let owed = peer.collab_changes().map_err(|e| e.to_string())?;
    if !owed.is_empty() {
        problems.push(format!(
            "{} changes owed after opening the entries",
            owed.len()
        ));
    }
    let count = original.slides().len();
    if peer.slides().len() != count {
        problems.push(format!(
            "{} slides, original has {count}",
            peer.slides().len()
        ));
    }
    // Format 2 is compared with format 1 byte for byte instead.
    let rendered = if layout == Layout::Shapes { count } else { 0 };
    for index in 0..rendered.min(peer.slides().len()) {
        let expected = original.render_slide(index, FINGERPRINT_WIDTH, fonts);
        let actual = peer.render_slide(index, FINGERPRINT_WIDTH, fonts);
        match (expected, actual) {
            (Ok(e), Ok(a)) if fingerprint_changed(&fingerprint(&e), &fingerprint(&a)) => {
                problems.push(format!("slide {} renders differently", index + 1));
            }
            (Ok(_), Err(e)) => problems.push(format!("slide {} failed to render: {e}", index + 1)),
            _ => {}
        }
    }
    let saved = peer.save().map_err(|e| e.to_string())?;
    let mut reopened = Presentation::open(saved.clone()).map_err(|e| e.to_string())?;
    let integrity = reopened.integrity_problems().map_err(|e| e.to_string())?;
    problems.extend(integrity.into_iter().map(|p| format!("saved package: {p}")));
    Ok((problems, saved))
}

#[test]
fn corpus_round_trips_through_collaborative_entries() {
    let root = default_corpus();
    let decks = discover(&root, &[]).expect("the corpus directory");
    let fonts = fonts();
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(deck) = decks.get(next.fetch_add(1, Ordering::Relaxed)) {
                    match check_collab(deck, &fonts) {
                        Ok(problems) => failures
                            .lock()
                            .unwrap()
                            .extend(problems.into_iter().map(|p| format!("{}: {p}", deck.key))),
                        Err(reason) if reason.contains("LFS") => {}
                        Err(reason) => failures
                            .lock()
                            .unwrap()
                            .push(format!("{}: {reason}", deck.key)),
                    }
                }
            });
        }
    });
    let mut failures = failures.into_inner().unwrap();
    failures.sort();
    assert!(
        failures.is_empty(),
        "{} problems:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// MACRO-7957 proof of concept: every slide text body goes through the
/// rich-text codec (`collab::text_body`). Each one the codec carries must read
/// back from its written XML unchanged, and every slide rendered with all its
/// bodies rewritten must look as before. Prints how many bodies the codec
/// carries and how their size compares with the raw XML.
#[test]
fn corpus_text_bodies_round_trip_through_rich_text() {
    use pptx_engine::collab::text_body::TextBody;
    use pptx_engine::xml::XmlDoc;

    let root = default_corpus();
    let decks = discover(&root, &[]).expect("the corpus directory");
    let fonts = fonts();
    let mut failures = Vec::new();
    let (mut total, mut carried, mut raw_bytes, mut content_bytes) = (0, 0, 0, 0);
    for deck in &decks {
        let bytes = std::fs::read(&deck.path).expect("the deck");
        if is_lfs_pointer(&bytes) {
            continue;
        }
        let Ok(mut pkg) = Package::open(bytes.clone()) else {
            continue;
        };
        let slides: Vec<String> = pkg
            .part_names()
            .filter(|n| n.starts_with("/ppt/slides/slide") && n.ends_with(".xml"))
            .map(str::to_owned)
            .collect();
        for name in &slides {
            let Ok(data) = pkg.read(name) else { continue };
            let Ok(mut doc) = XmlDoc::parse(&data, name) else {
                continue;
            };
            let bodies: Vec<_> = doc
                .descendants(doc.root())
                .into_iter()
                .filter(|&n| doc.local(n) == "txBody")
                .collect();
            for node in bodies {
                total += 1;
                let Some(record) = TextBody::from_xml(&doc, node) else {
                    continue;
                };
                carried += 1;
                raw_bytes += doc.fragment(node).to_bytes().len();
                // What a rich text stores: each span's text and marks once.
                content_bytes += record.head.len()
                    + serde_json::to_string(&record.to_delta()).map_or(0, |j| j.len());
                let written = record.to_xml();
                match TextBody::from_fragment(&written) {
                    Some(again) if again == record => {}
                    Some(_) => {
                        failures.push(format!("{} {name}: content changed on rewrite", deck.key))
                    }
                    None => failures.push(format!("{} {name}: rewrite unreadable", deck.key)),
                }
                let Ok(fresh) = XmlDoc::parse(written.as_bytes(), "txBody") else {
                    continue;
                };
                let grafted = doc.import(&fresh, fresh.root());
                doc.insert_before(node, grafted);
                doc.detach(node);
            }
            pkg.write(name, doc.to_bytes(), None);
        }
        let Ok(mut before) = Presentation::open(bytes) else {
            continue;
        };
        let Ok(saved) = pkg.save() else {
            failures.push(format!("{}: rewritten deck does not save", deck.key));
            continue;
        };
        let Ok(mut after) = Presentation::open(saved) else {
            failures.push(format!("{}: rewritten deck does not open", deck.key));
            continue;
        };
        for index in 0..before.slides().len() {
            let (Ok(a), Ok(b)) = (
                before.render_slide(index, FINGERPRINT_WIDTH, &fonts),
                after.render_slide(index, FINGERPRINT_WIDTH, &fonts),
            ) else {
                failures.push(format!("{} slide {}: render failed", deck.key, index + 1));
                continue;
            };
            if fingerprint_changed(&fingerprint(&a), &fingerprint(&b)) {
                failures.push(format!(
                    "{} slide {}: renders differently",
                    deck.key,
                    index + 1
                ));
            }
        }
    }
    eprintln!(
        "text bodies: {carried} of {total} carried; raw XML {raw_bytes} B, head + rich-text delta {content_bytes} B"
    );
    assert!(
        failures.is_empty(),
        "{} problems:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
