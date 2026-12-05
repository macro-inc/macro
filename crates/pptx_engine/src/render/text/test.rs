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

/// Caret x for each source character of the first line.
fn caret_xs(l: &TextLayout) -> Vec<(usize, f32)> {
    l.lines[0].stops.iter().map(|s| (s.index, s.x)).collect()
}

fn x_of(stops: &[(usize, f32)], index: usize) -> f32 {
    stops.iter().find(|s| s.0 == index).unwrap().1
}

#[test]
fn right_to_left_words_read_right_to_left_inside_left_to_right_text() {
    // "ab " then three Hebrew letters, then " cd".
    let l = lay(
        "<a:p><a:r><a:rPr lang=\"en-US\"/><a:t>ab \u{05D0}\u{05D1}\u{05D2} cd</a:t></a:r></a:p>",
        5_080_000,
    );
    let xs = caret_xs(&l);
    assert!(x_of(&xs, 0) < x_of(&xs, 1), "Latin left to right");
    // Each Hebrew letter's caret sits on its right edge, and the letters
    // run leftwards.
    assert!(x_of(&xs, 3) > x_of(&xs, 4));
    assert!(x_of(&xs, 4) > x_of(&xs, 5));
    // The Hebrew word stays between the Latin ones.
    assert!(x_of(&xs, 1) < x_of(&xs, 5));
    assert!(x_of(&xs, 3) < x_of(&xs, 7));
}

#[test]
fn right_to_left_paragraph_starts_on_the_right() {
    // Hebrew word, space, Latin word, in a right-to-left paragraph.
    let l = lay(
        "<a:p><a:pPr rtl=\"1\"/><a:r><a:rPr lang=\"he-IL\"/><a:t>\u{05D0}\u{05D1} ab</a:t></a:r></a:p>",
        5_080_000,
    );
    let xs = caret_xs(&l);
    // The paragraph's first word is drawn to the right of the Latin word,
    // which still reads left to right.
    assert!(x_of(&xs, 0) > x_of(&xs, 3));
    assert!(x_of(&xs, 3) < x_of(&xs, 4));
}

#[test]
fn numbers_in_arabic_text_read_left_to_right() {
    // An Arabic word, a space, and the Arabic-Indic digits 2024.
    let l = lay(
        "<a:p><a:pPr rtl=\"1\"/><a:r><a:rPr lang=\"ar-SA\"/><a:t>\u{0633}\u{0646}\u{0629} \u{0662}\u{0660}\u{0662}\u{0664}</a:t></a:r></a:p>",
        5_080_000,
    );
    let xs = caret_xs(&l);
    // The number is left of the word, its first digit leftmost.
    assert!(x_of(&xs, 4) < x_of(&xs, 2));
    assert!(x_of(&xs, 4) < x_of(&xs, 5));
    assert!(x_of(&xs, 5) < x_of(&xs, 6));
}

#[test]
fn right_to_left_paragraphs_indent_and_bullet_from_the_right() {
    // A 4-inch box (288 pt, 7.2 pt insets), half-inch left margin, hanging
    // bullet, right aligned.
    let l = lay(
        "<a:p><a:pPr marL=\"457200\" indent=\"-228600\" algn=\"r\" rtl=\"1\"><a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/></a:pPr><a:r><a:rPr lang=\"he-IL\"/><a:t>\u{05D0}\u{05D1}</a:t></a:r></a:p>",
        3_657_600,
    );
    let xs = caret_xs(&l);
    // The paragraph starts half an inch in from the right edge (the margin
    // is on the right), with the bullet in the hanging indent beside it.
    let right = 288.0 - 7.2;
    let start = x_of(&xs, 0);
    assert!((right - 36.0 - start).abs() < 0.5, "start {start}");
    let bullet = l
        .runs
        .iter()
        .flat_map(|r| r.glyphs.iter())
        .map(|g| g.x)
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(bullet > start, "bullet {bullet} right of the text {start}");
    assert!(bullet < right - 18.0 + 0.5, "bullet {bullet} in the indent");
}

#[test]
fn right_to_left_paragraphs_aligned_left_sit_on_the_left() {
    let l = lay(
        "<a:p><a:pPr algn=\"l\" rtl=\"1\"/><a:r><a:rPr lang=\"en-US\"/><a:t>ab</a:t></a:r></a:p>",
        3_657_600,
    );
    let xs = caret_xs(&l);
    assert!((x_of(&xs, 0) - 7.2).abs() < 0.5, "{xs:?}");
    assert!(x_of(&xs, 0) < x_of(&xs, 1));
}

#[test]
fn overrides_reverse_latin_text() {
    // a, RLO, b, c, PDF, d.
    let l = lay(
        "<a:p><a:r><a:rPr lang=\"en-US\"/><a:t>a\u{202E}bc\u{202C}d</a:t></a:r></a:p>",
        3_657_600,
    );
    let xs = caret_xs(&l);
    assert!(x_of(&xs, 2) > x_of(&xs, 3), "c is drawn left of b");
    assert!(x_of(&xs, 0) < x_of(&xs, 3) && x_of(&xs, 2) <= x_of(&xs, 5) + 0.01);
}

#[test]
fn right_to_left_tab_stops_count_from_the_right() {
    // A left stop two inches in: in a right-to-left paragraph the text after
    // the tab keeps its left edge two inches from the right edge.
    let l = lay(
        "<a:p><a:pPr algn=\"r\" rtl=\"1\"><a:tabLst><a:tab pos=\"1828800\" algn=\"l\"/></a:tabLst></a:pPr><a:r><a:rPr lang=\"en-US\"/><a:t>a\tb</a:t></a:r></a:p>",
        3_657_600,
    );
    let xs = caret_xs(&l);
    let right = 288.0 - 7.2;
    assert!((x_of(&xs, 2) - (right - 144.0)).abs() < 0.5, "{xs:?}");
    // The text before the tab starts at the right edge.
    assert!(x_of(&xs, 1) > right - 10.0, "{xs:?}");
}
