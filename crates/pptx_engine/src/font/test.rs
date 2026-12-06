use super::*;
use crate::test_support::fonts;

#[test]
fn registers_bundled_families() {
    let db = fonts();
    // 35 font files plus 4 synthetic Liberation Sans Narrow faces.
    assert_eq!(db.len(), 39);
    for fam in [
        "Gelasio",
        "Liberation Sans Narrow",
        "Carlito",
        "Caladea",
        "Liberation Sans",
        "Liberation Serif",
        "Liberation Mono",
        "DejaVu Sans",
        "STIX Two Math",
        "Noto Naskh Arabic",
        "Noto Sans Arabic",
        "Noto Serif Hebrew",
        "Noto Sans Hebrew",
    ] {
        assert!(db.has_family(fam), "{fam}");
    }
}

#[test]
fn substitutes_metric_compatible_fonts() {
    let db = fonts();
    let c = db.select("Calibri", false, false).unwrap();
    assert_eq!(db.family(c.face), "Carlito");
    let b = db.select("Arial", true, false).unwrap();
    assert_eq!(db.family(b.face), "Liberation Sans");
    assert!(!b.synthetic_bold);
    let t = db.select("Times New Roman", false, true).unwrap();
    assert_eq!(db.family(t.face), "Liberation Serif");
    let unknown = db.select("Some Corporate Serif", false, false).unwrap();
    assert_eq!(db.family(unknown.face), "Liberation Serif");
    let dv = db.select("DejaVu Sans", false, true).unwrap();
    assert!(dv.synthetic_italic, "no italic DejaVu bundled");
    assert!(db.missing_families().iter().any(|f| f == "Calibri"));
}

#[test]
fn calibri_metrics_and_advances_match_calibri() {
    let db = fonts();
    let c = db.select("Calibri", false, false).unwrap();
    let m = db.metrics(c.face);
    // Calibri's Windows metrics: usWinAscent 1950, usWinDescent 550 (2048 upem);
    // Carlito exposes the same values (and the same 1.2207 em line height).
    assert!((m.win_ascent - 1950.0 / 2048.0).abs() < 1e-3, "{m:?}");
    assert!((m.win_descent - 550.0 / 2048.0).abs() < 1e-3);
    assert!((m.ascent + m.descent + m.line_gap - 2500.0 / 2048.0).abs() < 1e-3);
    let shaped = db.shape_chars(c.face, &['H', 'i']);
    // Calibri 'H' advance is 1276/2048 em.
    assert!((shaped[0].1 - 1276.0 / 2048.0).abs() < 1e-4, "{shaped:?}");
}

#[test]
fn kerning_pairs() {
    let db = fonts();
    let c = db.select("Arial", false, false).unwrap();
    let a = db.glyph(c.face, 'A').unwrap();
    let v = db.glyph(c.face, 'V').unwrap();
    assert!(db.kerning(c.face, a, v) < 0.0, "AV kerns tighter");
    let o = db.glyph(c.face, 'o').unwrap();
    assert_eq!(db.kerning(c.face, o, o), 0.0);
}

#[test]
fn outlines_are_cached_paths() {
    let db = fonts();
    let c = db.select("Calibri", false, false).unwrap();
    let g = db.glyph(c.face, 'O').unwrap();
    let p = db.outline(c.face, g).unwrap();
    let b = p.bounds().unwrap();
    assert!(
        b.y < 0.0 && b.bottom() > 0.0,
        "y down: glyph spans the baseline slightly ({b:?})"
    );
    assert!(Arc::ptr_eq(&p, &db.outline(c.face, g).unwrap()));
    assert!(
        db.outline(c.face, db.glyph(c.face, ' ').unwrap())
            .is_none_or(|p| p.is_empty())
    );
}

#[test]
fn symbol_fonts_remap() {
    assert_eq!(remap_symbol(SymbolFont::Wingdings, '\u{a7}'), '\u{25AA}');
    assert_eq!(remap_symbol(SymbolFont::Wingdings, '\u{F0D8}'), '\u{27A2}');
    assert_eq!(remap_symbol(SymbolFont::Wingdings, '\u{fc}'), '\u{2713}');
    assert_eq!(remap_symbol(SymbolFont::Symbol, '\u{b7}'), '\u{2022}');
    assert_eq!(remap_symbol(SymbolFont::Symbol, 'a'), '\u{3b1}');
    assert_eq!(bundled_family_for("Calibri"), "Carlito");
    assert_eq!(bundled_family_for("Wingdings"), "DejaVu Sans");
    assert_eq!(bundled_family_for("Unknown Font"), "Liberation Sans");
}

#[test]
fn arabic_and_hebrew_fall_back_to_a_face_in_the_same_style() {
    let mut db = FontDb::new();
    for file in [
        "LiberationSerif-Regular.ttf",
        "LiberationSans-Regular.ttf",
        "NotoNaskhArabic-Regular.ttf",
        "NotoSansArabic-Regular.ttf",
        "NotoSerifHebrew-Regular.ttf",
        "NotoSansHebrew-Regular.ttf",
    ] {
        let path = format!("{}/fonts/{file}", env!("CARGO_MANIFEST_DIR"));
        db.register(std::fs::read(path).expect("font file"));
    }
    let serif = db.select("Times New Roman", false, false).unwrap().face;
    let sans = db.select("Arial", false, false).unwrap().face;
    let family = |prefer: FaceId, ch: char| {
        let c = db.fallback_for(ch, prefer, false, false).unwrap();
        db.family(c.face).to_owned()
    };
    assert_eq!(family(serif, '\u{0628}'), "Noto Naskh Arabic");
    assert_eq!(family(sans, '\u{0628}'), "Noto Sans Arabic");
    assert_eq!(family(serif, '\u{05D0}'), "Noto Serif Hebrew");
    assert_eq!(family(sans, '\u{05D0}'), "Noto Sans Hebrew");
    // Arabic families map to the matching Noto face.
    let simplified = db.select("Simplified Arabic", false, false).unwrap().face;
    assert_eq!(db.family(simplified), "Noto Naskh Arabic");
}

#[test]
fn georgia_uses_gelasio() {
    let db = fonts();
    let g = db.select("Georgia", true, true).unwrap();
    assert_eq!(db.family(g.face), "Gelasio");
    assert!(!g.synthetic_bold && !g.synthetic_italic);
}

#[test]
fn arial_narrow_is_liberation_sans_condensed_to_its_widths() {
    let db = fonts();
    let narrow = db.select("Arial Narrow", true, false).unwrap();
    let wide = db.select("Arial", true, false).unwrap();
    assert_eq!(db.family(narrow.face), "Liberation Sans Narrow");
    assert!(!narrow.synthetic_bold, "condensed from the bold face");
    assert!(db.missing_families().iter().any(|f| f == "Arial Narrow"));
    // Advances, kerning, and outlines are 0.82 of Arial's; vertical metrics are Arial's.
    let n = db.shape_chars(narrow.face, &['W', 'a']);
    let w = db.shape_chars(wide.face, &['W', 'a']);
    assert_eq!(n[0].0, w[0].0);
    assert!((n[0].1 - 0.82 * w[0].1).abs() < 1e-5, "{n:?} {w:?}");
    let g = n[0].0.unwrap();
    assert!((db.advance(narrow.face, g) - 0.82 * db.advance(wide.face, g)).abs() < 1e-5);
    assert_eq!(db.metrics(narrow.face), db.metrics(wide.face));
    let (l, r) = (
        db.glyph(wide.face, 'A').unwrap(),
        db.glyph(wide.face, 'V').unwrap(),
    );
    assert!((db.kerning(narrow.face, l, r) - 0.82 * db.kerning(wide.face, l, r)).abs() < 1e-6);
    let bounds = |id| db.outline(id, g).unwrap().bounds().unwrap();
    let (nb, wb) = (bounds(narrow.face), bounds(wide.face));
    assert!((nb.w - 0.82 * wb.w).abs() < 1e-4, "{nb:?} {wb:?}");
    assert!((nb.h - wb.h).abs() < 1e-5);
}
