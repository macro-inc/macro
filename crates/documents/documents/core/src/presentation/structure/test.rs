use super::*;
use pptx_engine::Presentation;

const FINANCIAL: &[u8] = include_bytes!(
    "../../../../../../engines/pptx/pptx_engine/tests/corpus/generated/tables-financial-statement.pptx"
);
const SECTIONED: &[u8] = include_bytes!(
    "../../../../../../engines/pptx/pptx_engine/tests/corpus/generated/slide-features.pptx"
);

fn outline(bytes: &[u8]) -> DeckOutline {
    Presentation::open(bytes.to_vec())
        .unwrap()
        .outline()
        .unwrap()
}

fn blank() -> DeckOutline {
    outline(&pptx_engine::blank::blank_deck().unwrap())
}

#[test]
fn a_blank_deck_lists_its_layouts_with_their_placeholders() {
    let read = structure(&blank(), 7, None).unwrap();

    assert_eq!(read.version, 7);
    assert_eq!(read.slide_count, 1);
    assert_eq!(read.slides.len(), 1);
    let names: Vec<&str> = read.layouts.iter().map(|l| l.name.as_str()).collect();
    assert!(names.contains(&"Title Slide"), "{names:?}");
    assert!(names.contains(&"Title and Content"), "{names:?}");
    let title_and_content = read
        .layouts
        .iter()
        .find(|l| l.name == "Title and Content")
        .unwrap();
    assert!(
        title_and_content.placeholders.iter().any(|p| p == "title"),
        "{:?}",
        title_and_content.placeholders
    );
    let title_slide = read
        .layouts
        .iter()
        .find(|l| l.name == "Title Slide")
        .unwrap();
    assert_eq!(title_slide.slide_ids, vec![read.slides[0].id]);
    assert!(read.theme.colors.iter().any(|c| c.name == "accent1"));
}

#[test]
fn a_blank_slide_has_placeholders_matched_to_its_layout() {
    let read = structure(&blank(), 1, None).unwrap();
    let slide = &read.slides[0];

    assert_eq!(slide.number, 1);
    assert_eq!(slide.layout, "Title Slide");
    let kinds: Vec<&str> = slide
        .shapes
        .iter()
        .filter_map(|s| s.placeholder.as_ref().map(|p| p.kind.as_str()))
        .collect();
    assert!(kinds.contains(&"ctrTitle"), "{kinds:?}");
}

#[test]
fn tables_and_slide_numbers_come_back_as_data() {
    let deck = outline(FINANCIAL);
    let read = structure(&deck, 1, None).unwrap();

    let table = read
        .slides
        .iter()
        .flat_map(|s| &s.shapes)
        .find_map(|s| s.table.as_ref())
        .expect("a table");
    assert!(table.rows.len() > 1);
    assert!(table.rows[0].iter().any(|cell| !cell.is_empty()));
    let source_ids: Vec<u32> = deck.slides.iter().map(|s| s.id).collect();
    let read_ids: Vec<u32> = read.slides.iter().map(|s| s.id).collect();
    assert_eq!(read_ids, source_ids);
}

#[test]
fn only_the_slides_asked_for_are_read() {
    let deck = outline(SECTIONED);
    let read = structure(&deck, 1, Some(&[2])).unwrap();

    assert_eq!(read.slide_count as usize, deck.slides.len());
    assert_eq!(read.slides.len(), 1);
    assert_eq!(read.slides[0].number, 2);
    assert_eq!(read.slides[0].id, deck.slides[1].id);
}

#[test]
fn a_slide_outside_the_deck_is_refused() {
    let deck = outline(SECTIONED);
    let slide_count = deck.slides.len();

    let error = structure(&deck, 1, Some(&[slide_count + 1])).unwrap_err();

    assert!(matches!(
        error,
        PresentationError::NoSuchSlide { slide, slide_count: count }
            if slide == slide_count + 1 && count == slide_count
    ));
}

#[test]
fn a_read_too_large_names_the_ranges_that_fit() {
    let mut deck = outline(SECTIONED);
    let template = deck.slides[0].clone();
    // Ten slides of about 9 KB of text each: about 90 KB in all.
    deck.slides = (0..10)
        .map(|index| {
            let mut slide = template.clone();
            slide.index = index;
            slide.id = 1000 + index as u32;
            slide.notes = Some("x".repeat(9_000));
            slide
        })
        .collect();

    let error = structure(&deck, 1, None).unwrap_err();

    let PresentationError::StructureTooLarge { ranges } = &error else {
        panic!("expected a too-large read, got {error:?}");
    };
    assert!(ranges.len() >= 2, "{ranges:?}");
    assert_eq!(
        ranges
            .first()
            .map(String::as_str)
            .map(|r| r.starts_with("1")),
        Some(true)
    );
    assert!(ranges.last().unwrap().ends_with("10"), "{ranges:?}");
    assert!(error.to_string().contains(&ranges.join(", ")));
    for range in ranges {
        let (first, last) = range
            .split_once('-')
            .map_or((range.as_str(), range.as_str()), |(a, b)| (a, b));
        let wanted: Vec<usize> =
            (first.parse::<usize>().unwrap()..=last.parse::<usize>().unwrap()).collect();
        assert!(
            structure(&deck, 1, Some(&wanted)).is_ok(),
            "slides {range} should fit in one read"
        );
    }
    // A single slide is always returned, however large.
    assert!(structure(&deck, 1, Some(&[3])).is_ok());
}
