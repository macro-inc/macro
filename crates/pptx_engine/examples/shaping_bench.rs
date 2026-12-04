//! MACRO-8053: times shaping every paragraph of the corpus three ways with
//! the same face: the engine's per-character mapping plus pair kerning,
//! harfrust, and rustybuzz. Run with
//! `cargo run --release -p pptx_engine --example shaping_bench --features shaping,shaping-rustybuzz-probe,embedded-fonts -- <decks...>`.

use pptx_engine::Presentation;
use pptx_engine::font::FontDb;
use pptx_engine::inspect::ShapeOutline;
use std::time::Instant;

const ROUNDS: usize = 20;

fn collect(shapes: &[ShapeOutline], out: &mut Vec<String>) {
    for s in shapes {
        for p in &s.paragraphs {
            if !p.text.is_empty() {
                out.push(p.text.clone());
            }
        }
        collect(&s.children, out);
    }
}

fn main() {
    let mut texts = Vec::new();
    for path in std::env::args().skip(1) {
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let Ok(mut deck) = Presentation::open(bytes) else { continue };
        let Ok(outline) = deck.outline() else { continue };
        for slide in &outline.slides {
            collect(&slide.shapes, &mut texts);
        }
    }
    let chars: usize = texts.iter().map(|t| t.chars().count()).sum();
    let db = FontDb::global();
    for family in ["Carlito", "Noto Naskh Arabic", "Noto Sans Hebrew"] {
        let Some(choice) = db.select(family, false, false) else {
            println!("{family}: not bundled");
            continue;
        };
        let face = choice.face;
        let (data, index) = db.face_data(face).expect("face");
        let rb = rustybuzz::Face::from_slice(data, index).expect("rustybuzz face");

        let t = Instant::now();
        let mut sink = 0f32;
        for _ in 0..ROUNDS {
            for text in &texts {
                let cs: Vec<char> = text.chars().collect();
                let shaped = db.shape_chars(face, &cs);
                let mut prev = None;
                for (g, adv) in shaped {
                    sink += adv;
                    if let (Some(p), Some(g)) = (prev, g) {
                        sink += db.kerning(face, p, g);
                    }
                    prev = g;
                }
            }
        }
        let current = t.elapsed();

        let t = Instant::now();
        for _ in 0..ROUNDS {
            for text in &texts {
                if let Some(s) = db.shape(face, text, true) {
                    sink += s.glyphs.iter().map(|g| g.advance).sum::<f32>();
                }
            }
        }
        let harfrust = t.elapsed();

        let t = Instant::now();
        for _ in 0..ROUNDS {
            for text in &texts {
                let mut buffer = rustybuzz::UnicodeBuffer::new();
                buffer.push_str(text);
                buffer.guess_segment_properties();
                let out = rustybuzz::shape(&rb, &[], buffer);
                sink += out.glyph_positions().iter().map(|p| p.x_advance as f32).sum::<f32>();
            }
        }
        let rustybuzz = t.elapsed();

        let per = |d: std::time::Duration| d.as_secs_f64() * 1e9 / (ROUNDS * chars) as f64;
        println!(
            "{family}: {} paragraphs, {chars} chars x {ROUNDS}: current {:.0} ns/char, harfrust {:.0} ns/char, rustybuzz {:.0} ns/char (sink {sink:.0})",
            texts.len(),
            per(current),
            per(harfrust),
            per(rustybuzz),
        );
    }
}
