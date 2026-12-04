use super::*;
use crate::test_support::fonts;

const ALL: ShapeFeatures = ShapeFeatures {
    kern: true,
    ligatures: true,
};

fn face(family: &str) -> FaceId {
    fonts().select(family, false, false).expect(family).face
}

#[test]
fn latin_text_maps_one_glyph_per_letter_with_advances() {
    let db = fonts();
    let carlito = face("Carlito");
    let shaped = db.shape(carlito, "Ab", RunDirection::Guess, ALL).unwrap();
    assert!(!shaped.rtl);
    let glyphs: Vec<u16> = shaped.glyphs.iter().map(|g| g.glyph).collect();
    assert_eq!(
        glyphs,
        vec![
            db.glyph(carlito, 'A').unwrap(),
            db.glyph(carlito, 'b').unwrap()
        ]
    );
    assert_eq!(shaped.glyphs[0].cluster, 0);
    assert_eq!(shaped.glyphs[1].cluster, 1);
    let advance = db.advance(carlito, glyphs[1]);
    assert!((shaped.glyphs[1].advance - advance).abs() < 1e-4);
}

#[test]
fn kerning_follows_the_feature_switch() {
    let db = fonts();
    let carlito = face("Carlito");
    let width = |kern| {
        db.shape(
            carlito,
            "AV",
            RunDirection::Guess,
            ShapeFeatures {
                kern,
                ligatures: true,
            },
        )
        .unwrap()
        .glyphs
        .iter()
        .map(|g| g.advance)
        .sum::<f32>()
    };
    assert!(width(true) < width(false), "AV kerns closer");
}

#[test]
fn arabic_shapes_right_to_left_and_joins() {
    let db = fonts();
    let naskh = face("Noto Naskh Arabic");
    // beh seen meem.
    let word = db
        .shape(naskh, "\u{0628}\u{0633}\u{0645}", RunDirection::Guess, ALL)
        .unwrap();
    assert!(word.rtl);
    // Visual order: the last letter (meem, byte 4) comes first.
    assert_eq!(word.glyphs.first().unwrap().cluster, 4);
    assert_eq!(word.glyphs.last().unwrap().cluster, 0);
    let alone = db
        .shape(naskh, "\u{0628}", RunDirection::Guess, ALL)
        .unwrap();
    let beh_alone: Vec<u16> = alone.glyphs.iter().map(|g| g.glyph).collect();
    let beh_joined: Vec<u16> = word
        .glyphs
        .iter()
        .filter(|g| g.cluster == 0)
        .map(|g| g.glyph)
        .collect();
    assert_ne!(beh_joined, beh_alone, "initial beh differs from isolated");
    // Lam before alef takes its lam-alef form.
    let lam_alef = db
        .shape(naskh, "\u{0644}\u{0627}", RunDirection::Guess, ALL)
        .unwrap();
    let lam_alone = db
        .shape(naskh, "\u{0644}", RunDirection::Guess, ALL)
        .unwrap();
    let lam: Vec<u16> = lam_alef
        .glyphs
        .iter()
        .filter(|g| g.cluster == 0)
        .map(|g| g.glyph)
        .collect();
    let alone: Vec<u16> = lam_alone.glyphs.iter().map(|g| g.glyph).collect();
    assert_ne!(lam, alone);
}

#[test]
fn hebrew_runs_right_to_left_in_visual_order() {
    let db = fonts();
    let hebrew = face("Noto Sans Hebrew");
    // shin, lamed: two bytes each.
    let shaped = db
        .shape(hebrew, "\u{05E9}\u{05DC}", RunDirection::Guess, ALL)
        .unwrap();
    assert!(shaped.rtl);
    let clusters: Vec<u32> = shaped.glyphs.iter().map(|g| g.cluster).collect();
    assert_eq!(clusters, vec![2, 0]);
}
