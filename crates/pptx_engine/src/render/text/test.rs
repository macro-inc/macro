use super::*;
use crate::model::presentation::Presentation;
use crate::model::shape::{Inherit, WalkCtx, resolve_tree, sp_tree};
use crate::test_support::{deck, fonts, text_box};

fn lay(xml: &str, w_emu: i64) -> TextLayout {
    let sp = text_box(2, 0, 0, w_emu, 1_270_000, xml);
    let mut p = Presentation::open(deck(&[&sp])).unwrap();
    let ctx = p.slide_context(0).unwrap();
    let tree = sp_tree(&ctx.slide.doc).unwrap();
    let shapes = resolve_tree(
        &WalkCtx {
            ctx: &ctx,
            inherit: Inherit::Slide,
        },
        &ctx.slide,
        tree,
    );
    let body = shapes[0].text.clone().unwrap();
    let w = w_emu as f32 / 12700.0;
    layout(&body, w, 100.0, fonts(), LayoutParams::from_body(&body))
}

#[test]
fn wraps_at_word_boundaries() {
    let l = lay(
        "<a:p><a:r><a:rPr lang=\"en-US\" sz=\"1800\"/><a:t>The quick brown fox jumps over the lazy dog</a:t></a:r></a:p>",
        1_270_000,
    );
    assert!(l.lines.len() >= 2, "{} lines", l.lines.len());
    for line in &l.lines {
        let last = line.stops.last().unwrap().x;
        assert!(last <= 100.0 - 7.2 + 0.5, "line overflows: {last}");
    }
    // Single spacing is 1.2× the font size, whatever the font.
    let pitch = l.lines[1].baseline - l.lines[0].baseline;
    assert!((pitch - 18.0 * 1.2).abs() < 0.01, "pitch {pitch}");
    // The first baseline sits one font size below the top inset.
    assert!(
        (l.lines[0].baseline - (3.6 + 18.0)).abs() < 0.01,
        "{}",
        l.lines[0].baseline
    );
}

#[test]
fn caret_stops_cover_every_character() {
    let l = lay(
        "<a:p><a:r><a:rPr lang=\"en-US\"/><a:t>ab</a:t></a:r><a:br><a:rPr lang=\"en-US\"/></a:br><a:r><a:rPr lang=\"en-US\"/><a:t>c</a:t></a:r></a:p>",
        2_540_000,
    );
    assert_eq!(l.lines.len(), 2);
    let idx: Vec<usize> = l.lines[0].stops.iter().map(|s| s.index).collect();
    assert_eq!(idx, vec![0, 1, 2]);
    let idx: Vec<usize> = l.lines[1].stops.iter().map(|s| s.index).collect();
    assert_eq!(idx, vec![3, 4], "the break occupies index 2");
}

#[test]
fn alignment_and_bullets() {
    let centered = lay(
        "<a:p><a:pPr algn=\"ctr\"/><a:r><a:rPr lang=\"en-US\"/><a:t>Hi</a:t></a:r></a:p>",
        2_540_000,
    );
    let first = centered.lines[0].stops[0].x;
    let last = centered.lines[0].stops.last().unwrap().x;
    assert!(
        ((first + last) / 2.0 - 100.0).abs() < 0.5,
        "centered in the 200pt box"
    );
    let numbered = lay(
        "<a:p><a:pPr marL=\"342900\" indent=\"-342900\"><a:buFont typeface=\"+mj-lt\"/><a:buAutoNum type=\"arabicPeriod\"/></a:pPr><a:r><a:rPr lang=\"en-US\"/><a:t>One</a:t></a:r></a:p><a:p><a:pPr marL=\"342900\" indent=\"-342900\"><a:buAutoNum type=\"arabicPeriod\"/></a:pPr><a:r><a:rPr lang=\"en-US\"/><a:t>Two</a:t></a:r></a:p>",
        2_540_000,
    );
    assert!(
        (numbered.lines[0].stops[0].x - (7.2 + 27.0)).abs() < 0.01,
        "text starts at marL"
    );
    // "1." + "One" + "2." + "Two".
    let glyphs: usize = numbered.runs.iter().map(|r| r.glyphs.len()).sum();
    assert_eq!(glyphs, 10);
}

#[test]
fn autonumber_formats() {
    assert_eq!(autonum_text("arabicPeriod", 3), "3.");
    assert_eq!(autonum_text("romanUcPeriod", 4), "IV.");
    assert_eq!(autonum_text("alphaLcParenR", 28), "bb)");
    assert_eq!(autonum_text("arabicParenBoth", 1), "(1)");
    assert_eq!(autonum_text("circleNumDbPlain", 2), "\u{2461}");
}

/// A tab whose stop lies past the right edge moves to the next line, where
/// it still advances to the first stop (PowerPoint and LibreOffice agree).
#[test]
fn tabs_that_do_not_fit_start_the_next_line() {
    // 140 pt of text width: the second tab's stop (144 pt) is past the edge.
    let l = lay(
        "<a:p><a:r><a:rPr lang=\"en-US\" sz=\"1200\"/><a:t>\tAlpha beta \tend</a:t></a:r></a:p>",
        1_960_880,
    );
    assert_eq!(l.lines.len(), 2);
    let second = &l.lines[1];
    assert_eq!(
        second.stops.first().unwrap().index,
        12,
        "the tab opens line 2"
    );
    let end = second.stops.iter().find(|s| s.index == 13).unwrap();
    assert!((end.x - (7.2 + 72.0)).abs() < 0.5, "{}", end.x);
}

/// With a hanging indent, a tab on the first line stops at the margin
/// before the default grid.
#[test]
fn hanging_indent_margin_is_the_first_tab_stop() {
    let l = lay(
        "<a:p><a:pPr marL=\"342900\" indent=\"-342900\"/><a:r><a:rPr lang=\"en-US\" sz=\"1800\"/><a:t>\t(A) taxes</a:t></a:r></a:p>",
        5_080_000,
    );
    let stop = l.lines[0].stops.iter().find(|s| s.index == 1).unwrap();
    assert!((stop.x - (7.2 + 27.0)).abs() < 0.1, "{}", stop.x);
    // Past the margin, default stops stay on the box-relative grid.
    let l = lay(
        "<a:p><a:pPr marL=\"342900\" indent=\"-342900\"/><a:r><a:rPr lang=\"en-US\" sz=\"1800\"/><a:t>\t\t(A) taxes</a:t></a:r></a:p>",
        5_080_000,
    );
    let stop = l.lines[0].stops.iter().find(|s| s.index == 2).unwrap();
    assert!((stop.x - (7.2 + 72.0)).abs() < 0.1, "{}", stop.x);
    // Without a hanging indent the default grid applies.
    let l = lay(
        "<a:p><a:r><a:rPr lang=\"en-US\" sz=\"1800\"/><a:t>\t(A) taxes</a:t></a:r></a:p>",
        5_080_000,
    );
    let stop = l.lines[0].stops.iter().find(|s| s.index == 1).unwrap();
    assert!(stop.x > 7.2 + 27.5, "{}", stop.x);
}

#[test]
fn arabic_after_digits_in_one_run_still_joins() {
    let glyphs = |text: &str| -> Vec<u16> {
        let l = lay(
            &format!(
                "<a:p><a:r><a:rPr lang=\"ar-SA\"><a:cs typeface=\"Noto Naskh Arabic\"/></a:rPr><a:t>{text}</a:t></a:r></a:p>"
            ),
            5_080_000,
        );
        l.runs
            .iter()
            .flat_map(|r| r.glyphs.iter().map(|g| g.id))
            .collect()
    };
    let naskh = fonts()
        .select("Noto Naskh Arabic", false, false)
        .unwrap()
        .face;
    let isolated_beh = fonts().glyph(naskh, '\u{0628}').unwrap();
    let joined = glyphs("\u{0628}\u{0628}");
    assert!(!joined.contains(&isolated_beh), "{joined:?}");
    // Digits and a space (no script of their own) share the segment.
    let mixed = glyphs("2024 \u{0628}\u{0628}");
    assert!(!mixed.contains(&isolated_beh), "{mixed:?}");
    for g in &joined {
        assert!(mixed.contains(g), "{g} missing from {mixed:?}");
    }
}

#[test]
fn a_joiner_stays_in_its_syllables_face() {
    // Ka, virama, zero-width joiner, ssa: the explicit half form of ka
    // before ssa. The joiner is no Indic letter (the cs font doesn't apply),
    // but it is drawn from the syllable's face so the syllable shapes whole.
    let l = lay(
        "<a:p><a:r><a:rPr lang=\"hi-IN\"><a:cs typeface=\"Mangal\"/></a:rPr><a:t>\u{0915}\u{094D}\u{200D}\u{0937}</a:t></a:r></a:p>",
        5_080_000,
    );
    let devanagari = fonts()
        .select("Noto Sans Devanagari", false, false)
        .unwrap()
        .face;
    let faces: Vec<FaceId> = l.runs.iter().map(|r| r.face).collect();
    assert_eq!(faces, vec![devanagari]);
    let glyphs: Vec<u16> = l
        .runs
        .iter()
        .flat_map(|r| r.glyphs.iter().map(|g| g.id))
        .collect();
    let virama = fonts().glyph(devanagari, '\u{094D}').unwrap();
    assert!(!glyphs.contains(&virama), "{glyphs:?}");
}

#[test]
fn spaced_letters_are_not_drawn_as_ligatures() {
    let glyph_count = |rpr: &str, ppr: &str| -> usize {
        let l = lay(
            &format!(
                "<a:p>{ppr}<a:r><a:rPr lang=\"en-US\" {rpr}><a:latin typeface=\"Carlito\"/></a:rPr><a:t>office</a:t></a:r></a:p>"
            ),
            5_080_000,
        );
        l.runs.iter().map(|r| r.glyphs.len()).sum()
    };
    // Carlito draws "ffi" as one ligature.
    assert!(glyph_count("", "") < 6);
    // With letter spacing, or spread across the line, each letter is drawn
    // on its own so it can move apart from the others.
    assert_eq!(glyph_count("spc=\"300\"", ""), 6);
    assert_eq!(glyph_count("", "<a:pPr algn=\"dist\"/>"), 6);
}

/// Lays out paragraphs `xml` in a 100-point-square box whose `a:bodyPr`
/// carries `body_pr` (attributes and children).
fn lay_body(body_pr: &str, xml: &str) -> TextLayout {
    let sp = text_box(2, 0, 0, 1_270_000, 1_270_000, xml).replace(
        r#"<a:bodyPr wrap="square" rtlCol="0"><a:spAutoFit/></a:bodyPr>"#,
        &format!("<a:bodyPr {body_pr}</a:bodyPr>"),
    );
    let mut p = Presentation::open(deck(&[&sp])).unwrap();
    let ctx = p.slide_context(0).unwrap();
    let tree = sp_tree(&ctx.slide.doc).unwrap();
    let shapes = resolve_tree(
        &WalkCtx {
            ctx: &ctx,
            inherit: Inherit::Slide,
        },
        &ctx.slide,
        tree,
    );
    let body = shapes[0].text.clone().unwrap();
    layout(&body, 100.0, 100.0, fonts(), LayoutParams::from_body(&body))
}

#[test]
fn the_first_space_before_and_last_space_after_need_spc_first_last_para() {
    // ECMA-376 Part 1, 21.1.2.1.1: without spcFirstLastPara, spacing
    // applies only between paragraphs.
    let para = "<a:p><a:pPr><a:spcBef><a:spcPts val=\"1200\"/></a:spcBef><a:spcAft><a:spcPts val=\"1200\"/></a:spcAft></a:pPr><a:r><a:rPr lang=\"en-US\" sz=\"1800\"/><a:t>x</a:t></a:r></a:p>";
    let two = format!("{para}{para}");
    let between = lay_body("anchor=\"b\">", &two);
    let line = 18.0 * 1.2;
    // Two lines and one 12 pt gap after the first and one before the second.
    assert!((between.content_height - (2.0 * line + 24.0 + 7.2)).abs() < 0.01);
    // Bottom-anchored text ends on the bottom inset, not 12 pt above it.
    let last = between.lines.last().unwrap().baseline;
    assert!((last - (100.0 - 3.6 - 18.0 * 0.2)).abs() < 0.01, "{last}");

    let all = lay_body("anchor=\"b\" spcFirstLastPara=\"1\">", &two);
    assert!((all.content_height - between.content_height - 24.0).abs() < 0.01);
    let last = all.lines.last().unwrap().baseline;
    assert!(
        (last - (100.0 - 3.6 - 18.0 * 0.2 - 12.0)).abs() < 0.01,
        "{last}"
    );
}
