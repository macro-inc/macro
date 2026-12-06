use super::*;
use pptx_engine::{EditOp, Presentation};

const DECK: &[u8] =
    include_bytes!("../../../../pptx_engine/tests/corpus/generated/kitchen-sink-financial.pptx");

fn edited(ops: serde_json::Value) -> Vec<u8> {
    let ops: Vec<EditOp> = serde_json::from_value(ops).unwrap();
    let mut pres = Presentation::open(DECK.to_vec()).unwrap();
    pres.apply(&ops, FontDb::global()).unwrap();
    pres.save().unwrap()
}

fn check(json: serde_json::Value, after: &[u8]) -> CheckResult {
    let check: Check = serde_json::from_value(json).unwrap();
    let before = Deck::open(DECK).unwrap();
    let mut after = Deck::open(after).unwrap();
    evaluate(&[check], &before, &mut after).remove(0)
}

/// Slide 1's id and the id of its title.
fn title() -> (u32, u32) {
    let deck = Deck::open(DECK).unwrap();
    let slide = &deck.outline().slides[0];
    let title = slide
        .shapes
        .iter()
        .find(|s| s.placeholder.as_deref().is_some_and(|p| p.contains("itle")))
        .expect("a title on slide 1");
    (slide.id, title.id)
}

fn retitled() -> Vec<u8> {
    let (slide, shape) = title();
    edited(serde_json::json!([
        {"op": "setText", "slide": slide, "shape": shape, "text": "Q3 FY2024 Results"},
        {"op": "formatText", "slide": slide, "shape": shape, "props": {"bold": true}}
    ]))
}

#[test]
fn text_checks_pass_on_the_edit_and_fail_without_it() {
    let (_, shape) = title();
    let json = serde_json::json!({"kind": "text", "slide": 1, "shape": {"id": shape}, "equals": "Q3 FY2024 Results"});
    assert!(check(json.clone(), &retitled()).passed);
    let untouched = check(json, DECK);
    assert!(!untouched.passed);
    assert!(
        untouched.detail.contains("expected \"Q3 FY2024 Results\""),
        "{untouched:?}"
    );
}

#[test]
fn run_prop_reads_bold_runs() {
    let (_, shape) = title();
    let json = serde_json::json!({"kind": "run_prop", "slide": 1, "shape": {"id": shape}, "prop": "bold", "equals": true});
    assert!(check(json.clone(), &retitled()).passed);
    let (slide, _) = title();
    let plain = edited(serde_json::json!([
        {"op": "formatText", "slide": slide, "shape": shape, "props": {"bold": false}}
    ]));
    assert!(!check(json, &plain).passed);
}

#[test]
fn unchanged_catches_collateral_edits() {
    let json = serde_json::json!({"kind": "unchanged", "except_slides": [1]});
    assert!(check(json.clone(), &retitled()).passed);
    assert!(check(json.clone(), DECK).passed);
    let deck = Deck::open(DECK).unwrap();
    let second = &deck.outline().slides[1];
    let shape = second.shapes.iter().find(|s| s.text_editable).unwrap();
    let collateral = edited(serde_json::json!([
        {"op": "setText", "slide": second.id, "shape": shape.id, "text": "oops"}
    ]));
    let result = check(json, &collateral);
    assert!(!result.passed);
    assert!(result.detail.contains("slide 2 changed"), "{result:?}");
}

#[test]
fn unchanged_catches_removed_and_added_slides() {
    let deck = Deck::open(DECK).unwrap();
    let last = deck.outline().slides.last().unwrap().id;
    let removed = edited(serde_json::json!([{"op": "deleteSlide", "slide": last}]));
    let json = serde_json::json!({"kind": "unchanged"});
    assert!(check(json.clone(), &removed).detail.contains("was removed"));
    let added = edited(serde_json::json!([{"op": "addSlide", "title": "New"}]));
    assert!(check(json, &added).detail.contains("1 slides were added"));
    let allowed = serde_json::json!({"kind": "unchanged", "allow_new_slides": true});
    assert!(check(allowed, &added).passed);
}

#[test]
fn slide_count_and_titles() {
    let n = Deck::open(DECK).unwrap().outline().slides.len();
    assert!(
        check(
            serde_json::json!({"kind": "slide_count", "equals": n}),
            DECK
        )
        .passed
    );
    let added = edited(serde_json::json!([{"op": "addSlide", "title": "Appendix"}]));
    let result = check(
        serde_json::json!({"kind": "slide_count", "equals": n}),
        &added,
    );
    assert!(!result.passed, "{result:?}");
}

#[test]
fn text_was_follows_a_shape_by_its_old_text() {
    let (_, shape) = title();
    let old = Deck::open(DECK).unwrap().outline().slides[0]
        .shapes
        .iter()
        .find(|s| s.id == shape)
        .map(|s| s.paragraphs[0].text.clone())
        .unwrap();
    let json = serde_json::json!({"kind": "text", "slide": 1, "shape": {"text_was": old}, "contains": "FY2024"});
    assert!(check(json, &retitled()).passed);
}

#[test]
fn no_overflow_flags_text_pushed_past_its_box() {
    let (slide, shape) = title();
    let long = "A much longer title that keeps going ".repeat(12);
    let shrunk = edited(serde_json::json!([
        {"op": "setText", "slide": slide, "shape": shape, "text": long},
        {"op": "formatBody", "slide": slide, "shape": shape, "props": {"autofit": "none"}}
    ]));
    let json = serde_json::json!({"kind": "no_overflow", "slides": [1]});
    assert!(check(json.clone(), DECK).passed);
    let result = check(json, &shrunk);
    assert!(!result.passed, "{result:?}");
}

#[test]
fn inside_slide_flags_shapes_moved_off_the_slide() {
    let (slide, shape) = title();
    let moved = edited(serde_json::json!([
        {"op": "setTransform", "slide": slide, "shape": shape, "x": 5000.0}
    ]));
    let json = serde_json::json!({"kind": "inside_slide", "slides": [1]});
    assert!(check(json.clone(), DECK).passed);
    assert!(!check(json, &moved).passed);
}

#[test]
fn unchanged_catches_formatting_only_edits() {
    let json = serde_json::json!({"kind": "unchanged", "except_slides": [1]});
    let deck = Deck::open(DECK).unwrap();
    let second = &deck.outline().slides[1];
    let shape = second.shapes.iter().find(|s| s.text_editable).unwrap();
    let bolded = edited(serde_json::json!([
        {"op": "formatText", "slide": second.id, "shape": shape.id, "props": {"bold": true}}
    ]));
    let result = check(json, &bolded);
    assert!(!result.passed);
    assert!(result.detail.contains("slide 2 changed"), "{result:?}");
}

#[test]
fn a_moved_slide_may_move_but_not_change() {
    let deck = Deck::open(DECK).unwrap();
    let slides = &deck.outline().slides;
    let last = slides.last().unwrap().id;
    let moved = edited(serde_json::json!([{"op": "moveSlide", "slide": last, "to": 1}]));
    let json = serde_json::json!({"kind": "unchanged", "moved_slides": [slides.len()]});
    assert!(check(json.clone(), &moved).passed);
    assert!(
        !check(serde_json::json!({"kind": "unchanged"}), &moved).passed,
        "a move without moved_slides is a reorder"
    );
    let shape = slides
        .last()
        .unwrap()
        .shapes
        .iter()
        .find(|s| s.text_editable)
        .unwrap()
        .id;
    let moved_and_edited = edited(serde_json::json!([
        {"op": "moveSlide", "slide": last, "to": 1},
        {"op": "setText", "slide": last, "shape": shape, "text": "changed"}
    ]));
    let result = check(json, &moved_and_edited);
    assert!(!result.passed, "{result:?}");
}
