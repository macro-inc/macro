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
    assert!(!lam.is_empty(), "the pair draws something at the lam");
    assert_ne!(lam, alone);
}

/// `data` without the font table `tag` (an sfnt with one face).
fn without_table(data: &[u8], tag: &[u8; 4]) -> Vec<u8> {
    let be16 = |at: usize| u16::from_be_bytes([data[at], data[at + 1]]);
    let be32 = |at: usize| u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
    let tables: Vec<([u8; 4], u32, &[u8])> = (0..usize::from(be16(4)))
        .map(|i| 12 + 16 * i)
        .filter(|&at| &data[at..at + 4] != tag)
        .map(|at| {
            let (offset, len) = (be32(at + 8) as usize, be32(at + 12) as usize);
            (
                data[at..at + 4].try_into().unwrap(),
                be32(at + 4),
                &data[offset..offset + len],
            )
        })
        .collect();
    let mut out = data[..12].to_vec();
    out[4..6].copy_from_slice(&(tables.len() as u16).to_be_bytes());
    let mut offset = 12 + 16 * tables.len();
    for (tag, checksum, body) in &tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum.to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        offset += body.len().next_multiple_of(4);
    }
    for (_, _, body) in &tables {
        out.extend_from_slice(body);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out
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

#[test]
fn a_face_without_joining_lookups_joins_through_its_presentation_forms() {
    let naskh = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts/NotoNaskhArabic-Regular.ttf"),
    )
    .unwrap();
    let mut db = FontDb::new();
    let face = db.register(without_table(&naskh, b"GSUB"))[0];
    let glyphs = |text: &str| -> Vec<(u32, u16)> {
        db.shape(face, text, RunDirection::Guess, ALL)
            .unwrap()
            .glyphs
            .iter()
            .map(|g| (g.cluster, g.glyph))
            .collect()
    };
    let form = |c: char| {
        db.glyph(face, c)
            .expect("the face maps the presentation form")
    };
    // beh beh: final beh (byte 2) drawn first, then initial beh.
    assert_eq!(
        glyphs("\u{0628}\u{0628}"),
        vec![(2, form('\u{FE90}')), (0, form('\u{FE91}'))]
    );
    // Lam alef: the isolated lam-alef ligature, at the lam.
    assert_eq!(glyphs("\u{0644}\u{0627}"), vec![(0, form('\u{FEFB}'))]);
}

#[test]
fn a_segment_ends_where_one_script_meets_another() {
    let admitted = |text: &str| {
        let mut run = ScriptRun::default();
        text.chars()
            .take_while(|&c| run.admits(c))
            .collect::<String>()
    };
    // Spaces, digits and punctuation join the Latin letters before them;
    // the Arabic letter starts the next segment.
    assert_eq!(admitted("AB 2024, \u{0628}\u{0628}"), "AB 2024, ");
    // Leading digits and a space take the script of the letters after them.
    assert_eq!(
        admitted("2024 \u{0628}\u{0628} A"),
        "2024 \u{0628}\u{0628} "
    );
    // A combining mark stays with its letter.
    assert_eq!(admitted("e\u{0301}\u{05E9}"), "e\u{0301}");
}

#[test]
fn devanagari_reorders_and_joins_into_one_cluster_per_syllable() {
    let db = fonts();
    let face = face("Noto Sans Devanagari");
    let clusters = |text: &str| -> Vec<u32> {
        db.shape(face, text, RunDirection::LeftToRight, ALL)
            .unwrap()
            .glyphs
            .iter()
            .map(|g| g.cluster)
            .collect()
    };
    let glyphs = |text: &str| -> Vec<u16> {
        db.shape(face, text, RunDirection::LeftToRight, ALL)
            .unwrap()
            .glyphs
            .iter()
            .map(|g| g.glyph)
            .collect()
    };
    let ka = db.glyph(face, 'क').unwrap();
    // Ka + vowel sign i: the matra is drawn before the consonant, in the
    // consonant's cluster.
    let ki = glyphs("कि");
    assert_eq!(ki.len(), 2);
    assert_eq!(ki[1], ka);
    assert_ne!(ki[0], db.glyph(face, '\u{093F}').unwrap());
    assert_eq!(clusters("कि"), vec![0, 0]);
    // Ka + virama + ssa: one conjunct glyph.
    assert_eq!(glyphs("क्ष").len(), 1);
    // Ra + virama + ka: the ra becomes a reph above, after the ka.
    let rka = glyphs("र्क");
    assert_eq!(rka.len(), 2);
    assert_eq!(rka[0], ka);
}

#[test]
fn every_indic_script_has_a_bundled_face() {
    let db = fonts();
    for text in ["हि", "বা", "ਪੰ", "ગુ", "ଓ", "த", "తె", "ಕ", "മ"] {
        let c = text.chars().next().unwrap();
        let carlito = face("Carlito");
        let fallback = db.fallback_for(c, carlito, false, false).expect(text);
        assert!(
            db.family(fallback.face).starts_with("Noto Sans "),
            "{text}: {}",
            db.family(fallback.face)
        );
        assert!(
            db.shape(fallback.face, text, RunDirection::LeftToRight, ALL)
                .is_some()
        );
    }
    // Windows' Indic fonts are drawn with them.
    assert_eq!(
        db.family(db.select("Mangal", false, false).unwrap().face),
        "Noto Sans Devanagari"
    );
}
