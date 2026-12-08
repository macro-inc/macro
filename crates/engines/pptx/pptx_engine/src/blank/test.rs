use super::*;
use crate::edit::EditOp;
use crate::model::presentation::Presentation;
use crate::test_support::fonts;

const LAYOUT_NAMES: [&str; 11] = [
    "Title Slide",
    "Title and Content",
    "Section Header",
    "Two Content",
    "Comparison",
    "Title Only",
    "Blank",
    "Content with Caption",
    "Picture with Caption",
    "Title and Vertical Text",
    "Vertical Title and Text",
];

fn blank() -> Presentation {
    Presentation::blank().unwrap()
}

#[test]
fn a_blank_deck_is_one_empty_title_slide_at_16_by_9() {
    let mut pres = blank();

    assert_eq!(pres.slide_size(), SLIDE_SIZE);
    let outline = pres.outline().unwrap();
    assert_eq!(outline.slides.len(), 1);
    let slide = &outline.slides[0];
    assert_eq!(slide.id, FIRST_SLIDE_ID);
    assert!(
        slide
            .shapes
            .iter()
            .all(|shape| shape.paragraphs.iter().all(|p| p.text.is_empty()))
    );
}

#[test]
fn a_blank_deck_offers_the_standard_eleven_layouts() {
    let outline = blank().outline().unwrap();

    let names: Vec<&str> = outline
        .layouts
        .iter()
        .map(|layout| layout.name.as_str())
        .collect();
    assert_eq!(names, LAYOUT_NAMES);
}

#[test]
fn a_blank_deck_is_a_sound_package_that_round_trips() {
    let mut pres = blank();

    assert!(pres.integrity_problems().unwrap().is_empty());
    let saved = pres.save().unwrap();
    let mut reopened = Presentation::open(saved).unwrap();
    assert!(reopened.integrity_problems().unwrap().is_empty());
}

#[test]
fn every_layout_takes_a_new_slide_with_a_title() {
    let mut pres = blank();
    let ops: Vec<EditOp> = LAYOUT_NAMES
        .iter()
        .map(|name| EditOp::AddSlide {
            layout: Some((*name).to_owned()),
            after: None,
            title: (*name != "Blank").then(|| format!("{name} title")),
            body: None,
        })
        .collect();

    pres.apply(&ops, fonts()).unwrap();

    let outline = pres.outline().unwrap();
    assert_eq!(outline.slides.len(), 12);
    for (slide, name) in outline.slides[1..].iter().zip(LAYOUT_NAMES) {
        if name == "Blank" {
            continue;
        }
        let title = format!("{name} title");
        assert!(
            slide
                .shapes
                .iter()
                .any(|shape| shape.paragraphs.iter().any(|p| p.text == title)),
            "{name}: {slide:#?}"
        );
    }
    assert!(pres.integrity_problems().unwrap().is_empty());
}

#[test]
fn a_blank_deck_renders() {
    let mut pres = blank();

    let raster = pres.render_slide(0, 320, fonts()).unwrap();

    assert_eq!((raster.width, raster.height), (320, 180));
}

#[test]
fn every_blank_deck_is_the_same() {
    assert_eq!(blank_deck().unwrap(), blank_deck().unwrap());
}
