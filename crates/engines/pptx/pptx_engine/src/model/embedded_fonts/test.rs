use super::*;
use crate::test_support::{deck_with_embedded_fonts, fonts, text_box};

const CALADEA: &[u8] = include_bytes!("../../../fonts/Caladea-Regular.ttf");
const CALADEA_BOLD: &[u8] = include_bytes!("../../../fonts/Caladea-Bold.ttf");

/// `sfnt` with its OS/2 `fsType` set to `fs_type`.
fn with_fs_type(sfnt: &[u8], fs_type: u16) -> Vec<u8> {
    let mut data = sfnt.to_vec();
    let tables = usize::from(u16::from_be_bytes([data[4], data[5]]));
    let os2 = (0..tables)
        .map(|i| 12 + i * 16)
        .find(|&record| &data[record..record + 4] == b"OS/2")
        .map(|record| u32::from_be_bytes(data[record + 8..record + 12].try_into().unwrap()))
        .unwrap() as usize;
    data[os2 + 8..os2 + 10].copy_from_slice(&fs_type.to_be_bytes());
    data
}

fn slide(typeface: &str) -> String {
    text_box(
        2,
        457200,
        457200,
        8229600,
        1828800,
        &format!(
            r#"<a:p><a:r><a:rPr lang="en-US" sz="4400"><a:latin typeface="{typeface}"/></a:rPr><a:t>Handgloves embedded</a:t></a:r></a:p>"#
        ),
    )
}

#[test]
fn lists_embedded_fonts_with_their_status() {
    let restricted = with_fs_type(CALADEA, 0x0002);
    let preview = with_fs_type(CALADEA, 0x0004);
    let bytes = deck_with_embedded_fonts(
        &[&slide("Brand Serif")],
        &[
            ("Brand Serif", "regular", "font1.fntdata", CALADEA),
            ("Brand Serif", "bold", "font2.fntdata", CALADEA_BOLD),
            ("Locked", "regular", "font3.fntdata", &restricted),
            ("Viewable", "regular", "font4.fntdata", &preview),
            ("Broken", "italic", "font5.fntdata", b"garbage"),
        ],
    );
    let mut pres = Presentation::open(bytes).unwrap();
    let list = pres.embedded_fonts().unwrap();
    let summary: Vec<(&str, FontSlot, EmbeddedFontStatus)> = list
        .iter()
        .map(|f| (f.typeface.as_str(), f.slot, f.status))
        .collect();
    assert_eq!(
        summary,
        vec![
            (
                "Brand Serif",
                FontSlot::Regular,
                EmbeddedFontStatus::Installable
            ),
            (
                "Brand Serif",
                FontSlot::Bold,
                EmbeddedFontStatus::Installable
            ),
            ("Locked", FontSlot::Regular, EmbeddedFontStatus::Restricted),
            (
                "Viewable",
                FontSlot::Regular,
                EmbeddedFontStatus::PreviewPrint
            ),
            ("Broken", FontSlot::Italic, EmbeddedFontStatus::Unreadable),
        ]
    );
    assert_eq!(list[0].part, "/ppt/fonts/font1.fntdata");
}

#[test]
fn embedded_faces_serve_their_family_for_this_document_only() {
    let restricted = with_fs_type(CALADEA, 0x0002);
    let bytes = deck_with_embedded_fonts(
        &[&slide("Brand Serif")],
        &[
            ("Brand Serif", "regular", "font1.fntdata", CALADEA),
            ("Brand Serif", "bold", "font2.fntdata", CALADEA_BOLD),
            ("Locked", "regular", "font3.fntdata", &restricted),
        ],
    );
    let base = fonts();
    let mut pres = Presentation::open(bytes).unwrap();
    let db = pres.document_font_db(base).unwrap();

    let regular = db.select("Brand Serif", false, false).unwrap();
    assert_eq!(db.family(regular.face), "Brand Serif");
    assert!(!regular.synthetic_bold);
    let bold = db.select("brand serif", true, false).unwrap();
    assert_eq!(db.family(bold.face), "Brand Serif");
    assert_ne!(bold.face, regular.face);
    assert!(!bold.synthetic_bold);

    // A restricted font is not drawn: its family falls back as before.
    let locked = db.select("Locked", false, false).unwrap();
    assert_eq!(db.family(locked.face), "Liberation Sans");

    // The host's database never sees the document's fonts.
    assert!(!base.has_family("Brand Serif"));
    // The overlay is built once per host revision, and not stacked.
    assert!(Arc::ptr_eq(&db, &pres.document_font_db(base).unwrap()));
    assert!(pres.document_font_db(&db).is_none());
}

#[test]
fn embedded_fonts_change_the_rendering() {
    let embedded = deck_with_embedded_fonts(
        &[&slide("Brand Serif")],
        &[("Brand Serif", "regular", "font1.fntdata", CALADEA)],
    );
    let plain = deck_with_embedded_fonts(&[&slide("Brand Serif")], &[]);
    let with = Presentation::open(embedded)
        .unwrap()
        .render_slide(0, 480, fonts())
        .unwrap();
    let without = Presentation::open(plain)
        .unwrap()
        .render_slide(0, 480, fonts())
        .unwrap();
    assert_ne!(with.pixels, without.pixels);
}

#[test]
fn embedded_families_are_not_missing() {
    let bytes = deck_with_embedded_fonts(
        &[&format!(
            "{}{}",
            slide("Brand Serif"),
            text_box(
                3,
                457200,
                3000000,
                8229600,
                1828800,
                r#"<a:p><a:r><a:rPr lang="en-US"><a:latin typeface="Nowhere Sans"/></a:rPr><a:t>x</a:t></a:r></a:p>"#
            )
        )],
        &[("Brand Serif", "regular", "font1.fntdata", CALADEA)],
    );
    let mut base_with_fonts = FontDb::new();
    base_with_fonts.register(CALADEA_BOLD.to_vec());
    let mut pres = Presentation::open(bytes).unwrap();
    pres.render_slide(0, 240, &base_with_fonts).unwrap();
    let missing = pres.missing_fonts(&base_with_fonts);
    assert!(missing.iter().any(|m| m == "Nowhere Sans"), "{missing:?}");
    assert!(!missing.iter().any(|m| m == "Brand Serif"), "{missing:?}");
}

#[test]
fn saving_keeps_the_font_parts() {
    let bytes = deck_with_embedded_fonts(
        &[&slide("Brand Serif")],
        &[("Brand Serif", "regular", "font1.fntdata", CALADEA)],
    );
    let mut pres = Presentation::open(bytes).unwrap();
    pres.render_slide(0, 240, fonts()).unwrap();
    let mut reopened = Presentation::open(pres.save().unwrap()).unwrap();
    assert_eq!(
        reopened.embedded_fonts().unwrap()[0].status,
        EmbeddedFontStatus::Installable
    );
}

#[test]
fn compressed_embeds_are_drawn() {
    // A MicroType Express compressed EOT, as PowerPoint writes.
    let mtx: &[u8] =
        include_bytes!("../../../../../font_db/src/mtx/testdata/NotoSansHebrew-Regular.mtx");
    let mut eot = vec![0u8; 102];
    let size = (eot.len() + mtx.len()) as u32;
    eot[0..4].copy_from_slice(&size.to_le_bytes());
    eot[4..8].copy_from_slice(&(mtx.len() as u32).to_le_bytes());
    eot[8..12].copy_from_slice(&0x0002_0001u32.to_le_bytes());
    eot[12..16].copy_from_slice(&0x4u32.to_le_bytes());
    eot[34..36].copy_from_slice(&0x504Cu16.to_le_bytes());
    eot.extend_from_slice(mtx);
    let bytes = deck_with_embedded_fonts(
        &[&slide("Squeezed")],
        &[("Squeezed", "regular", "font1.fntdata", &eot)],
    );
    let mut pres = Presentation::open(bytes).unwrap();
    assert_eq!(
        pres.embedded_fonts().unwrap()[0].status,
        EmbeddedFontStatus::Installable
    );
    let mut base = FontDb::new();
    base.register(CALADEA.to_vec());
    pres.render_slide(0, 240, &base).unwrap();
    assert!(!pres.missing_fonts(&base).iter().any(|m| m == "Squeezed"));
}

#[test]
fn structural_edits_keep_the_document_font_database() {
    let bytes = deck_with_embedded_fonts(
        &[&slide("Brand Serif")],
        &[("Brand Serif", "regular", "font1.fntdata", CALADEA)],
    );
    let base = fonts();
    let mut pres = Presentation::open(bytes).unwrap();
    let before = pres.document_font_db(base).unwrap();
    let id = pres.slides()[0].id;
    pres.apply(&[crate::EditOp::DuplicateSlide { slide: id }], base)
        .unwrap();
    assert_eq!(pres.slides().len(), 2);
    assert!(Arc::ptr_eq(&before, &pres.document_font_db(base).unwrap()));
}

#[test]
fn files_that_only_look_like_fonts_are_unreadable() {
    let bytes = deck_with_embedded_fonts(
        &[&slide("Brand Serif")],
        &[(
            "Brand Serif",
            "regular",
            "font1.fntdata",
            b"\x00\x01\x00\x00 junk",
        )],
    );
    let mut pres = Presentation::open(bytes).unwrap();
    assert_eq!(
        pres.embedded_fonts().unwrap()[0].status,
        EmbeddedFontStatus::Unreadable
    );
}

#[test]
fn outlines_without_fonts_build_no_document_database() {
    let bytes = deck_with_embedded_fonts(
        &[&slide("Brand Serif")],
        &[("Brand Serif", "regular", "font1.fntdata", CALADEA)],
    );
    let base = fonts();
    let mut pres = Presentation::open(bytes).unwrap();
    let db = pres.document_font_db(base).unwrap();
    assert!(pres.document_font_db(&FontDb::new()).is_none());
    pres.outline().unwrap();
    // The real database's overlay is still the cached one.
    assert!(Arc::ptr_eq(&db, &pres.document_font_db(base).unwrap()));
}

#[test]
fn missing_fonts_ignore_an_overlay_built_on_another_database() {
    let bytes = deck_with_embedded_fonts(
        &[&format!(
            "{}{}",
            slide("Brand Serif"),
            text_box(
                3,
                457200,
                3000000,
                8229600,
                1828800,
                r#"<a:p><a:r><a:rPr lang="en-US"><a:latin typeface="Carlito"/></a:rPr><a:t>x</a:t></a:r></a:p>"#
            )
        )],
        &[("Brand Serif", "regular", "font1.fntdata", CALADEA)],
    );
    let mut sparse = FontDb::new();
    sparse.register(CALADEA_BOLD.to_vec());
    let mut pres = Presentation::open(bytes).unwrap();
    // Drawn with a database that lacks Carlito, the overlay notes it missing.
    pres.render_slide(0, 240, &sparse).unwrap();
    assert!(pres.missing_fonts(&sparse).iter().any(|m| m == "Carlito"));
    // Another database, which has Carlito, does not inherit that.
    assert!(!pres.missing_fonts(fonts()).iter().any(|m| m == "Carlito"));
}

#[test]
fn a_family_the_host_registers_later_is_no_longer_missing() {
    let bytes = deck_with_embedded_fonts(
        &[&format!(
            "{}{}",
            slide("Brand Serif"),
            text_box(
                3,
                457200,
                3000000,
                8229600,
                1828800,
                r#"<a:p><a:r><a:rPr lang="en-US"><a:latin typeface="Carlito"/></a:rPr><a:t>x</a:t></a:r></a:p>"#
            )
        )],
        &[("Brand Serif", "regular", "font1.fntdata", CALADEA)],
    );
    let mut host = FontDb::new();
    host.register(CALADEA_BOLD.to_vec());
    let mut pres = Presentation::open(bytes).unwrap();
    pres.render_slide(0, 240, &host).unwrap();
    assert!(pres.missing_fonts(&host).iter().any(|m| m == "Carlito"));
    host.register(include_bytes!("../../../fonts/Carlito-Regular.ttf").to_vec());
    pres.render_slide(0, 240, &host).unwrap();
    assert!(!pres.missing_fonts(&host).iter().any(|m| m == "Carlito"));
}

#[test]
fn lists_the_font_families_the_text_names() {
    let bytes = crate::test_support::deck(&[
        &slide("Brand Serif"),
        &format!(
            "{}{}",
            slide("Brand Serif"),
            text_box(
                3,
                0,
                0,
                914400,
                914400,
                r#"<a:p><a:r><a:rPr lang="en-US"><a:latin typeface="+mj-lt"/></a:rPr><a:t>x</a:t></a:r></a:p>"#
            )
        ),
    ]);
    let mut pres = Presentation::open(bytes).unwrap();
    let theme = pres.theme_for(None);
    let families = pres.font_families();
    assert!(families.iter().any(|f| f == "Brand Serif"), "{families:?}");
    // The theme's body font, which the master's styles name everywhere, leads.
    assert_eq!(families.first(), Some(&theme.minor.latin));
    assert!(families.contains(&theme.major.latin));
    assert!(families.contains(&theme.minor.latin));
    assert!(!families.iter().any(|f| f.starts_with('+')));
}

#[test]
fn families_still_missing_stay_listed_after_the_host_registers_another() {
    let bytes = deck_with_embedded_fonts(
        &[&format!(
            "{}{}{}",
            slide("Brand Serif"),
            text_box(
                3,
                457200,
                3000000,
                8229600,
                914400,
                r#"<a:p><a:r><a:rPr lang="en-US"><a:latin typeface="Carlito"/></a:rPr><a:t>x</a:t></a:r></a:p>"#
            ),
            text_box(
                4,
                457200,
                4000000,
                8229600,
                914400,
                r#"<a:p><a:r><a:rPr lang="en-US"><a:latin typeface="Nowhere Sans"/></a:rPr><a:t>y</a:t></a:r></a:p>"#
            )
        )],
        &[("Brand Serif", "regular", "font1.fntdata", CALADEA)],
    );
    let mut host = FontDb::new();
    host.register(CALADEA_BOLD.to_vec());
    let mut pres = Presentation::open(bytes).unwrap();
    pres.render_slide(0, 240, &host).unwrap();
    host.register(include_bytes!("../../../fonts/Carlito-Regular.ttf").to_vec());
    // Not drawn again yet: Carlito is now available, Nowhere Sans still missing.
    let missing = pres.missing_fonts(&host);
    assert!(!missing.iter().any(|m| m == "Carlito"), "{missing:?}");
    assert!(missing.iter().any(|m| m == "Nowhere Sans"), "{missing:?}");
}

#[test]
fn hands_out_the_regular_bytes_of_a_drawn_embedded_family() {
    let restricted = with_fs_type(CALADEA, 0x0002);
    let bytes = deck_with_embedded_fonts(
        &[&slide("Éclat Serif")],
        &[
            ("Éclat Serif", "bold", "font1.fntdata", CALADEA_BOLD),
            ("Éclat Serif", "regular", "font2.fntdata", CALADEA),
            ("Locked", "regular", "font3.fntdata", &restricted),
        ],
    );
    let mut pres = Presentation::open(bytes).unwrap();
    let data = pres.embedded_font_data(" éclat serif ").unwrap();
    assert_eq!(data.as_slice(), CALADEA);
    assert!(pres.embedded_font_data("Locked").is_none());
    assert!(pres.embedded_font_data("Nowhere").is_none());
}

#[test]
fn lists_every_character_the_text_uses_once() {
    let bytes = crate::test_support::deck(&[&text_box(
        2,
        0,
        0,
        914400,
        914400,
        r#"<a:p><a:r><a:rPr lang="ja-JP"/><a:t>売上 売上 abc</a:t></a:r></a:p>"#,
    )]);
    let mut pres = Presentation::open(bytes).unwrap();
    let chars = pres.text_characters();
    assert!(chars.contains('売') && chars.contains('上') && chars.contains('c'));
    assert_eq!(chars.matches('売').count(), 1);
}
