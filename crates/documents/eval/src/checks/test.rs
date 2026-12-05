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
    evaluate(&[check], &before, &mut after, None).remove(0)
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
fn chart_selector_finds_the_slides_only_chart() {
    // Slide 4 has one chart; slide 1 has none.
    let one = check(
        serde_json::json!({"kind": "chart_type", "slide": 4, "shape": {"chart": true}, "equals": "column"}),
        DECK,
    );
    assert!(one.passed, "{}", one.detail);
    let none = check(
        serde_json::json!({"kind": "chart_type", "slide": 1, "shape": {"chart": true}, "equals": "column"}),
        DECK,
    );
    assert!(none.detail.contains("no chart"), "{}", none.detail);
}

#[test]
fn slides_preserved_catches_deletions_but_allows_edits() {
    let (slide, title) = title();
    let retitled = edited(
        serde_json::json!([{"op": "setText", "slide": slide, "shape": title, "text": "New"}]),
    );
    assert!(check(serde_json::json!({"kind": "slides_preserved"}), &retitled).passed);
    let deleted = edited(serde_json::json!([{"op": "deleteSlide", "slide": slide}]));
    let result = check(serde_json::json!({"kind": "slides_preserved"}), &deleted);
    assert!(
        result.detail.contains("slide 1 was deleted"),
        "{}",
        result.detail
    );
}

#[test]
fn reply_checks_read_the_reply() {
    let check: Check =
        serde_json::from_value(serde_json::json!({"kind": "reply", "contains_any": ["only 8"]}))
            .unwrap();
    let before = Deck::open(DECK).unwrap();
    let mut after = Deck::open(DECK).unwrap();
    let said = evaluate(
        std::slice::from_ref(&check),
        &before,
        &mut after,
        Some("The deck has Only 8 slides."),
    );
    assert!(said[0].passed);
    let silent = evaluate(&[check], &before, &mut after, None);
    assert!(
        silent[0].detail.contains("no reply"),
        "{}",
        silent[0].detail
    );
}

#[test]
fn no_overlap_flags_text_dropped_on_text() {
    let (slide, title) = title();
    let moved = edited(
        serde_json::json!([{"op": "setTransform", "slide": slide, "shape": title, "y": 306}]),
    );
    let result = check(
        serde_json::json!({"kind": "no_overlap", "slides": [1]}),
        &moved,
    );
    assert!(result.detail.contains("overlap"), "{}", result.detail);
    assert!(check(serde_json::json!({"kind": "no_overlap"}), DECK).passed);
}

#[test]
fn contrast_flags_white_text_on_white() {
    let (slide, title) = title();
    let white = edited(
        serde_json::json!([{"op": "formatText", "slide": slide, "shape": title, "props": {"color": "FFFFFF"}}]),
    );
    let result = check(
        serde_json::json!({"kind": "contrast", "slides": [1]}),
        &white,
    );
    assert!(
        result.detail.contains(&format!("shape {title}")),
        "{}",
        result.detail
    );
    let navy = edited(
        serde_json::json!([{"op": "formatText", "slide": slide, "shape": title, "props": {"color": "1F4E79"}}]),
    );
    let ok = check(
        serde_json::json!({"kind": "contrast", "slides": [1]}),
        &navy,
    );
    assert!(ok.passed, "{}", ok.detail);
}

#[test]
fn header_footer_wants_the_placeholders_and_no_drawn_copies() {
    let blank = pptx_engine::blank::blank_deck().unwrap();
    let slide = Deck::open(&blank).unwrap().outline().slides[0].id;
    let run = |ops: serde_json::Value, json: serde_json::Value| {
        let ops: Vec<EditOp> = serde_json::from_value(ops).unwrap();
        let mut pres = Presentation::open(blank.clone()).unwrap();
        pres.apply(&ops, FontDb::global()).unwrap();
        let after = pres.save().unwrap();
        let check: Check = serde_json::from_value(json).unwrap();
        let before = Deck::open(&blank).unwrap();
        evaluate(&[check], &before, &mut Deck::open(&after).unwrap(), None).remove(0)
    };
    let wanted =
        serde_json::json!({"kind": "header_footer", "slide_number": true, "footer": "internal"});
    let none = run(serde_json::json!([]), wanted.clone());
    assert!(none.detail.contains("no slide number"), "{}", none.detail);
    let set = serde_json::json!([{"op": "setHeaderFooter", "slideNumber": true, "footer": true, "footerText": "Internal"}]);
    let shown = run(set.clone(), wanted);
    assert!(shown.passed, "{}", shown.detail);

    let chrome = serde_json::json!({"kind": "no_drawn_chrome", "footer": "Internal"});
    assert!(run(set, chrome.clone()).passed);
    let drawn = run(
        serde_json::json!([
            {"op": "addShape", "slide": slide, "shape": {"kind": "textBox", "text": "Internal"}, "x": 20, "y": 500, "w": 200, "h": 20},
            {"op": "addShape", "slide": slide, "shape": {"kind": "textBox", "text": "1 / 4"}, "x": 860, "y": 500, "w": 60, "h": 20},
            {"op": "addShape", "slide": slide, "shape": {"kind": "textBox", "text": "2"}, "x": 40, "y": 40, "w": 40, "h": 40}
        ]),
        chrome,
    );
    assert!(
        drawn.detail.contains("\"Internal\"")
            && drawn.detail.contains("\"1 / 4\"")
            && !drawn.detail.contains("\"2\""),
        "{}",
        drawn.detail
    );
}

#[test]
fn page_numbers() {
    for (text, number) in [
        ("3", 3),
        ("Slide 3", 3),
        ("page 12", 12),
        ("3 / 5", 3),
        ("3 of 5", 3),
        (" 04 ", 4),
    ] {
        assert_eq!(page_number(text), Some(number), "{text}");
    }
    for no in ["", "18%", "Q3 2026", "$75", "Step 3", "1/2/3"] {
        assert_eq!(page_number(no), None, "{no}");
    }
}

#[test]
fn no_overlap_allows_a_badge_on_a_card_clear_of_its_text() {
    let blank = pptx_engine::blank::blank_deck().unwrap();
    let slide = Deck::open(&blank).unwrap().outline().slides[0].id;
    let check = |badge_y: f32| {
        let add: Vec<EditOp> = serde_json::from_value(serde_json::json!([
            {"op": "addShape", "slide": slide, "shape": {"kind": "shape", "preset": "rect", "text": "File in the expense app"}, "x": 300, "y": 150, "w": 250, "h": 250},
            {"op": "addShape", "slide": slide, "shape": {"kind": "shape", "preset": "ellipse", "text": "1"}, "x": 320, "y": badge_y, "w": 40, "h": 40}
        ]))
        .unwrap();
        let mut pres = Presentation::open(blank.clone()).unwrap();
        pres.apply(&add, FontDb::global()).unwrap();
        let ids: Vec<u32> = pres.outline().unwrap().slides[0]
            .shapes
            .iter()
            .filter(|s| s.placeholder.is_none())
            .map(|s| s.id)
            .collect();
        let fill: Vec<EditOp> = serde_json::from_value(serde_json::json!(ids
            .iter()
            .map(|id| serde_json::json!({"op": "setFill", "slide": slide, "shape": id, "fill": {"kind": "solid", "color": "1D4ED8"}}))
            .collect::<Vec<_>>()))
        .unwrap();
        pres.apply(&fill, FontDb::global()).unwrap();
        let after = pres.save().unwrap();
        let check: Check =
            serde_json::from_value(serde_json::json!({"kind": "no_overlap"})).unwrap();
        let before = Deck::open(&blank).unwrap();
        evaluate(&[check], &before, &mut Deck::open(&after).unwrap(), None).remove(0)
    };
    let clear = check(165.0);
    assert!(clear.passed, "{}", clear.detail);
    let covering = check(260.0);
    assert!(covering.detail.contains("overlap"), "{}", covering.detail);
}
