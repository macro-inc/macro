use super::order::{key_between, keys_between, reorder_keys};
use super::*;
use crate::edit::EditOp;
use crate::test_support::{deck, fonts, text_box};

fn para(text: &str) -> String {
    format!("<a:p><a:r><a:rPr lang=\"en-US\" sz=\"2000\"/><a:t>{text}</a:t></a:r></a:p>")
}

/// A two-slide deck seeded into shared entries, with two peers opened from them.
fn peers() -> (Entries, Presentation, Presentation) {
    let one = format!(
        "{}{}",
        text_box(2, 0, 0, 3_000_000, 500_000, &para("Title")),
        text_box(3, 0, 600_000, 3_000_000, 500_000, &para("Body"))
    );
    let two = text_box(2, 0, 0, 3_000_000, 500_000, &para("Second"));
    let mut seeding = Presentation::open(deck(&[&one, &two])).unwrap();
    seeding.enable_collab(1);
    let entries = Entries::from_changes(&seeding.collab_changes().unwrap()).unwrap();
    let a = Presentation::from_entries(entries.clone(), 2).unwrap();
    let b = Presentation::from_entries(entries.clone(), 3).unwrap();
    (entries, a, b)
}

fn ops(json: serde_json::Value) -> Vec<EditOp> {
    serde_json::from_value(json).unwrap()
}

fn edit(pres: &mut Presentation, json: serde_json::Value) -> Vec<CollabChange> {
    pres.apply(&ops(json), fonts()).unwrap();
    pres.collab_changes().unwrap()
}

/// The string-map entry a change writes (panics on a text change).
fn entry(change: &CollabChange) -> &EntryChange {
    match change {
        CollabChange::Entry(c) => c,
        CollabChange::Text(c) => panic!("a text change: {c:?}"),
    }
}

fn texts(pres: &mut Presentation) -> Vec<Vec<String>> {
    pres.outline()
        .unwrap()
        .slides
        .into_iter()
        .map(|s| {
            s.shapes
                .into_iter()
                .map(|sh| {
                    sh.paragraphs
                        .iter()
                        .map(|p| p.text.as_str())
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .collect()
        })
        .collect()
}

fn assert_valid(pres: &mut Presentation) {
    let mut reopened = Presentation::open(pres.save().unwrap()).unwrap();
    let problems = reopened.integrity_problems().unwrap();
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn seeding_describes_every_part_once() {
    let (entries, mut a, _) = peers();
    assert_eq!(entries.get(container::META, "format"), Some("1"));
    assert_eq!(entries.map(container::SLIDES).len(), 2);
    assert_eq!(entries.map(container::SLIDE_ORDER).len(), 2);
    // Two shapes on slide one, one on slide two, each with a position.
    assert_eq!(entries.map(container::SHAPES).len(), 3);
    assert_eq!(entries.map(container::SHAPE_ORDER).len(), 3);
    // Slides are stored without their shapes.
    let slide = entries
        .get(container::PARTS, "/ppt/slides/slide1.xml")
        .unwrap();
    assert!(!slide.contains("Title"), "{slide}");
    // A peer opened from the entries reads the same deck and owes nothing.
    assert_eq!(texts(&mut a), [vec!["Title", "Body"], vec!["Second"]]);
    assert!(a.collab_changes().unwrap().is_empty());
    assert_valid(&mut a);
}

#[test]
fn concurrent_edits_to_different_shapes_merge() {
    let (_, mut a, mut b) = peers();
    let slide = a.slides()[0].id;
    let from_a = edit(
        &mut a,
        serde_json::json!([{ "op": "setText", "slide": slide, "shape": 2, "text": "Title from A" }]),
    );
    let from_b = edit(
        &mut b,
        serde_json::json!([{ "op": "setText", "slide": slide, "shape": 3, "text": "Body from B" }]),
    );
    // Each edit touches one shape entry.
    assert_eq!(from_a.len(), 1, "{from_a:#?}");
    assert_eq!(entry(&from_a[0]).container, container::SHAPES);
    let result = a.apply_collab_changes(&from_b).unwrap();
    assert_eq!(result.changed_slides, [slide]);
    assert!(!result.structure_changed);
    b.apply_collab_changes(&from_a).unwrap();
    let expected = [vec!["Title from A", "Body from B"], vec!["Second"]];
    assert_eq!(texts(&mut a), expected);
    assert_eq!(texts(&mut b), expected);
    assert_eq!(a.collab_entries(), b.collab_entries());
    // Applying remote changes owes nothing back.
    assert!(a.collab_changes().unwrap().is_empty());
    assert!(b.collab_changes().unwrap().is_empty());
    assert_valid(&mut a);
}

#[test]
fn concurrent_new_slides_and_shapes_never_collide() {
    let (_, mut a, mut b) = peers();
    let first = a.slides()[0].id;
    let from_a = edit(
        &mut a,
        serde_json::json!([
            { "op": "addSlide", "after": first, "title": "From A" },
            { "op": "addShape", "slide": first, "shape": { "kind": "textBox", "text": "Note A" }, "x": 10, "y": 300, "w": 200, "h": 40 }
        ]),
    );
    let from_b = edit(
        &mut b,
        serde_json::json!([
            { "op": "addSlide", "title": "From B" },
            { "op": "addShape", "slide": first, "shape": { "kind": "textBox", "text": "Note B" }, "x": 10, "y": 360, "w": 200, "h": 40 }
        ]),
    );
    let result = a.apply_collab_changes(&from_b).unwrap();
    assert!(result.structure_changed);
    b.apply_collab_changes(&from_a).unwrap();
    for pres in [&mut a, &mut b] {
        let outline = pres.outline().unwrap();
        let titles: Vec<_> = outline.slides.iter().map(|s| s.title.clone()).collect();
        assert_eq!(
            titles,
            [
                None,
                Some("From A".to_owned()),
                None,
                Some("From B".to_owned())
            ]
        );
        let first: Vec<_> = outline.slides[0]
            .shapes
            .iter()
            .flat_map(|s| s.paragraphs.iter().map(|p| p.text.clone()))
            .collect();
        assert_eq!(first, ["Title", "Body", "Note A", "Note B"]);
    }
    assert_eq!(a.collab_entries(), b.collab_entries());
    assert_valid(&mut a);
    assert_valid(&mut b);
}

#[test]
fn reordering_and_deleting_slides_merge() {
    let (_, mut a, mut b) = peers();
    let (one, two) = (a.slides()[0].id, a.slides()[1].id);
    let from_a = edit(
        &mut a,
        serde_json::json!([{ "op": "moveSlide", "slide": two, "to": 0 }]),
    );
    // A move rewrites one position key, not the slide list.
    assert!(
        from_a
            .iter()
            .all(|c| entry(c).container == container::SLIDE_ORDER),
        "{from_a:#?}"
    );
    let from_b = edit(
        &mut b,
        serde_json::json!([{ "op": "setText", "slide": one, "shape": 3, "text": "Edited" }]),
    );
    a.apply_collab_changes(&from_b).unwrap();
    b.apply_collab_changes(&from_a).unwrap();
    let expected = [vec!["Second"], vec!["Title", "Edited"]];
    assert_eq!(texts(&mut a), expected);
    assert_eq!(texts(&mut b), expected);

    let from_b = edit(
        &mut b,
        serde_json::json!([{ "op": "deleteSlide", "slide": two }]),
    );
    let result = a.apply_collab_changes(&from_b).unwrap();
    assert!(result.structure_changed);
    assert_eq!(texts(&mut a), [vec!["Title", "Edited"]]);
    assert_eq!(a.collab_entries(), b.collab_entries());
    assert_valid(&mut a);
}

#[test]
fn undoing_through_the_entries_restores_the_shape() {
    let (entries, mut a, mut b) = peers();
    let slide = a.slides()[0].id;
    let forward = edit(
        &mut a,
        serde_json::json!([{ "op": "setText", "slide": slide, "shape": 2, "text": "Changed" }]),
    );
    b.apply_collab_changes(&forward).unwrap();
    // The inverse of a change is the old value of the same entries.
    let inverse: Vec<CollabChange> = forward
        .iter()
        .map(|c| {
            let c = entry(c);
            EntryChange {
                value: entries.get(&c.container, &c.key).map(str::to_owned),
                ..c.clone()
            }
            .into()
        })
        .collect();
    a.apply_collab_changes(&inverse).unwrap();
    b.apply_collab_changes(&inverse).unwrap();
    assert_eq!(texts(&mut a)[0], ["Title", "Body"]);
    assert_eq!(texts(&mut b)[0], ["Title", "Body"]);
}

#[test]
fn fractional_keys_order_and_reuse() {
    let keys = keys_between(None, None, 5);
    assert!(keys.windows(2).all(|w| w[0] < w[1]), "{keys:?}");
    let between = key_between(Some(&keys[1]), Some(&keys[2]));
    assert!(keys[1] < between && between < keys[2]);
    let existing: BTreeMap<String, String> = ["a", "b", "c"]
        .iter()
        .zip(&keys)
        .map(|(id, key)| ((*id).to_owned(), key.clone()))
        .collect();
    // Moving one item rewrites only its key.
    let order: Vec<String> = ["b", "c", "a"].iter().map(|s| (*s).to_owned()).collect();
    let changed = reorder_keys(&existing, &order);
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert!(changed["a"] > existing["c"]);
    // Inserting gives only the new item a key.
    let order: Vec<String> = ["a", "new", "b", "c"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let changed = reorder_keys(&existing, &order);
    assert_eq!(changed.keys().collect::<Vec<_>>(), ["new"]);
    assert!(existing["a"] < changed["new"] && changed["new"] < existing["b"]);
}

/// Shared maps in a layout newer than this engine reads are refused, at
/// open and when a peer moves them there mid-session, never misread.
#[test]
fn a_newer_layout_is_refused() {
    let (entries, mut a, _) = peers();
    let newer = |version: &str| -> CollabChange {
        EntryChange {
            container: container::META.into(),
            key: "format".into(),
            value: Some(version.into()),
        }
        .into()
    };

    let mut moved = entries.clone();
    moved
        .apply(&[newer(&(FORMAT_VERSION + 1).to_string())])
        .unwrap();
    assert!(matches!(
        Presentation::from_entries(moved, 4),
        Err(Error::NewerFormat { found, known })
            if found == FORMAT_VERSION + 1 && known == FORMAT_VERSION
    ));
    let mut garbled = entries.clone();
    garbled.apply(&[newer("two")]).unwrap();
    assert!(matches!(
        Presentation::from_entries(garbled, 4),
        Err(Error::NewerFormat { .. })
    ));
    let mut current = entries.clone();
    current
        .apply(&[newer(&FORMAT_VERSION.to_string())])
        .unwrap();
    assert!(Presentation::from_entries(current, 4).is_ok());

    let before = texts(&mut a);
    assert!(matches!(
        a.apply_collab_changes(&[newer(&(FORMAT_VERSION + 1).to_string())]),
        Err(Error::NewerFormat { .. })
    ));
    assert_eq!(texts(&mut a), before);
    assert_eq!(a.collab_entries(), Some(&entries));
}

/// [`peers`] in format 2.
fn text_peers() -> (Entries, Presentation, Presentation) {
    let one = format!(
        "{}{}",
        text_box(2, 0, 0, 3_000_000, 500_000, &para("Title")),
        text_box(3, 0, 600_000, 3_000_000, 500_000, &para("Body"))
    );
    let two = text_box(2, 0, 0, 3_000_000, 500_000, &para("Second"));
    let mut seeding = Presentation::open(deck(&[&one, &two])).unwrap();
    seeding.enable_collab_with(1, Layout::Text);
    let entries = Entries::from_changes(&seeding.collab_changes().unwrap()).unwrap();
    let a = Presentation::from_entries(entries.clone(), 2).unwrap();
    let b = Presentation::from_entries(entries.clone(), 3).unwrap();
    (entries, a, b)
}

/// The text changes among `changes`; shape entries written with them (an
/// autofit box resizing) never carry the text.
fn text_changes(changes: &[CollabChange]) -> Vec<&TextChange> {
    for entry in changes.iter().filter_map(CollabChange::entry) {
        let value = entry.value.as_deref().unwrap_or_default();
        assert!(!value.contains("<a:t>"), "text in {entry:?}");
    }
    changes
        .iter()
        .filter_map(|c| match c {
            CollabChange::Text(c) => Some(c),
            CollabChange::Entry(_) => None,
        })
        .collect()
}

const SLIDE_ONE: &str = "/ppt/slides/slide1.xml";

#[test]
fn format_two_shares_text_bodies_as_rich_text() {
    let (entries, mut a, _) = text_peers();
    assert_eq!(entries.get(container::META, "format"), Some("2"));
    let keys: Vec<&String> = entries.texts.keys().collect();
    assert_eq!(
        keys,
        [
            "/ppt/slides/slide1.xml|2|2",
            "/ppt/slides/slide1.xml|3|3",
            "/ppt/slides/slide2.xml|2|2"
        ]
    );
    let title = entries.text("/ppt/slides/slide1.xml|2|2").unwrap();
    let text: String = title.body.chars.iter().map(|c| c.ch).collect();
    assert_eq!(text, "Title\n");
    assert_eq!(title.hash, title.body.hash());
    // The shape keeps a placeholder instead of its text.
    let shape = entries
        .get(container::SHAPES, "/ppt/slides/slide1.xml|2")
        .unwrap();
    assert!(!shape.contains("Title"), "{shape}");
    assert!(shape.contains("macroText=\"2\""), "{shape}");
    // A peer opened from the entries reads the same deck and owes nothing.
    assert_eq!(texts(&mut a), [vec!["Title", "Body"], vec!["Second"]]);
    assert!(a.collab_changes().unwrap().is_empty());
    assert_valid(&mut a);
}

/// Untouched bodies are written back as they were read: a deck opened from
/// format 2 has the same slide bytes as one opened from format 1.
#[test]
fn format_two_keeps_untouched_slides_byte_identical() {
    let (shapes, _, _) = peers();
    let (text, _, _) = text_peers();
    let main = assemble::main_part(&shapes);
    for slide in ["/ppt/slides/slide1.xml", "/ppt/slides/slide2.xml"] {
        let from_shapes = assemble::part(&shapes, slide, main.as_deref()).unwrap();
        let from_text = assemble::part(&text, slide, main.as_deref()).unwrap();
        assert_eq!(
            from_shapes.map(String::from_utf8),
            from_text.map(String::from_utf8)
        );
    }
}

#[test]
fn typing_writes_a_text_delta_not_the_shape() {
    let (_, mut a, mut b) = text_peers();
    let slide = a.slides()[0].id;
    let changes = edit(
        &mut a,
        serde_json::json!([{ "op": "insertText", "slide": slide, "shape": 2,
            "at": { "paragraph": 0, "offset": 5 }, "text": " 🎉!" }]),
    );
    let typed = text_changes(&changes);
    assert_eq!(typed.len(), 1, "{changes:#?}");
    let change = typed[0];
    assert_eq!(change.text, "/ppt/slides/slide1.xml|2|2");
    let TextEdit::Update { head, delta } = &change.edit else {
        panic!("{change:?}");
    };
    assert_eq!(*head, None);
    let [
        text_body::DeltaOp::Retain { retain: 5, .. },
        text_body::DeltaOp::Insert { insert, attributes },
    ] = delta.as_slice()
    else {
        panic!("{delta:?}");
    };
    assert_eq!(insert, " 🎉!");
    assert_eq!(attributes.get("ra:sz").map(String::as_str), Some("2000"));
    // On the wire: the delta in JSON, counted in UTF-16 units.
    let json = serde_json::to_value(&changes).unwrap();
    let index = changes
        .iter()
        .position(|c| matches!(c, CollabChange::Text(_)))
        .unwrap();
    assert_eq!(json[index]["op"], "update");
    assert_eq!(json[index]["text"], "/ppt/slides/slide1.xml|2|2");
    let back: Vec<CollabChange> = serde_json::from_value(json).unwrap();
    assert_eq!(back, changes);

    b.apply_collab_changes(&changes).unwrap();
    assert_eq!(texts(&mut b)[0], ["Title 🎉!", "Body"]);
    assert_eq!(a.collab_entries(), b.collab_entries());
    assert!(b.collab_changes().unwrap().is_empty());
    // Typing after the emoji counts it as two units.
    let more = edit(
        &mut b,
        serde_json::json!([{ "op": "insertText", "slide": slide, "shape": 2,
            "at": { "paragraph": 0, "offset": 8 }, "text": "?" }]),
    );
    let TextEdit::Update { delta, .. } = &text_changes(&more)[0].edit else {
        panic!("{more:?}");
    };
    assert!(
        matches!(delta[0], text_body::DeltaOp::Retain { retain: 9, .. }),
        "{delta:?}"
    );
    a.apply_collab_changes(&more).unwrap();
    assert_eq!(texts(&mut a)[0], ["Title 🎉!?", "Body"]);
    assert_valid(&mut a);
}

/// Two people typing in one text box both keep their characters: the
/// shared text merges them (here, as the web app sends it back: the
/// merged text whole).
#[test]
fn concurrent_typing_in_one_text_box_merges() {
    let (entries, mut a, mut b) = text_peers();
    let slide = a.slides()[0].id;
    let key = "/ppt/slides/slide1.xml|2|2";
    let from_a = edit(
        &mut a,
        serde_json::json!([{ "op": "insertText", "slide": slide, "shape": 2,
            "at": { "paragraph": 0, "offset": 5 }, "text": " end" }]),
    );
    let from_b = edit(
        &mut b,
        serde_json::json!([{ "op": "insertText", "slide": slide, "shape": 2,
            "at": { "paragraph": 0, "offset": 0 }, "text": "Big " }]),
    );
    // What the rich text holds once both deltas are in.
    let mut merged = entries.text(key).unwrap().clone();
    for change in text_changes(&from_a)
        .into_iter()
        .chain(text_changes(&from_b))
    {
        let TextEdit::Update { delta, .. } = &change.edit else {
            panic!("{change:?}");
        };
        let base = &merged.body.chars;
        let delta = text_body::from_utf16(base, delta).unwrap();
        // B's insert at 0 commutes with A's at the end of the base.
        merged.body.apply(&delta);
    }
    let text: String = merged.body.chars.iter().map(|c| c.ch).collect();
    assert_eq!(text, "Big Title end\n");
    // With the shape entry as the last writer left it (here: the same).
    let mut remote: Vec<CollabChange> = from_b
        .iter()
        .filter(|c| c.entry().is_some())
        .cloned()
        .collect();
    remote.push(CollabChange::Text(TextChange {
        text: key.into(),
        edit: TextEdit::Set { entry: merged },
    }));
    a.apply_collab_changes(&remote).unwrap();
    b.apply_collab_changes(&remote).unwrap();
    assert_eq!(texts(&mut a)[0], ["Big Title end", "Body"]);
    assert_eq!(texts(&mut b)[0], ["Big Title end", "Body"]);
    assert!(a.collab_changes().unwrap().is_empty());
    assert!(b.collab_changes().unwrap().is_empty());
    assert_valid(&mut a);
}

#[test]
fn deleting_a_shape_deletes_its_text() {
    let (_, mut a, mut b) = text_peers();
    let slide = a.slides()[0].id;
    let changes = edit(
        &mut a,
        serde_json::json!([{ "op": "deleteShape", "slide": slide, "shape": 3 }]),
    );
    assert!(
        changes.iter().any(|c| matches!(c,
        CollabChange::Text(TextChange { text, edit: TextEdit::Delete })
            if text == "/ppt/slides/slide1.xml|3|3")),
        "{changes:#?}"
    );
    b.apply_collab_changes(&changes).unwrap();
    assert_eq!(texts(&mut b)[0], ["Title"]);
    assert_eq!(a.collab_entries(), b.collab_entries());
    // A late edit to the deleted text changes nothing.
    let late = [CollabChange::Text(TextChange {
        text: "/ppt/slides/slide1.xml|3|3".into(),
        edit: TextEdit::Update {
            head: None,
            delta: vec![text_body::DeltaOp::Insert {
                insert: "x".into(),
                attributes: Default::default(),
            }],
        },
    })];
    b.apply_collab_changes(&late).unwrap();
    assert_eq!(texts(&mut b)[0], ["Title"]);
}

/// A format-1 room moves to format 2 in one batch of changes, and a peer
/// that receives it follows the new layout.
#[test]
fn upgrading_moves_format_one_to_format_two() {
    let (_, mut a, mut b) = peers();
    assert_eq!(a.collab_layout(), Some(Layout::Shapes));
    a.upgrade_collab_layout().unwrap();
    let changes = a.collab_changes().unwrap();
    assert!(
        changes.contains(
            &EntryChange {
                container: container::META.into(),
                key: "format".into(),
                value: Some("2".into()),
            }
            .into()
        )
    );
    let sets = changes
        .iter()
        .filter(|c| {
            matches!(
                c,
                CollabChange::Text(TextChange {
                    edit: TextEdit::Set { .. },
                    ..
                })
            )
        })
        .count();
    assert_eq!(sets, 3);
    // Shapes keep their bodies until their part next changes.
    assert!(
        changes
            .iter()
            .filter_map(CollabChange::entry)
            .all(|c| c.container != container::SHAPES),
        "{changes:#?}"
    );
    b.apply_collab_changes(&changes).unwrap();
    assert_eq!(b.collab_layout(), Some(Layout::Text));
    assert_eq!(a.collab_entries(), b.collab_entries());
    assert!(b.collab_changes().unwrap().is_empty());
    assert_eq!(texts(&mut b), [vec!["Title", "Body"], vec!["Second"]]);
    // The upgraded slides read back byte for byte.
    let (shapes, _, _) = peers();
    let upgraded = b.collab_entries().unwrap();
    let main = assemble::main_part(&shapes);
    assert_eq!(
        assemble::part(&shapes, SLIDE_ONE, main.as_deref()).unwrap(),
        assemble::part(upgraded, SLIDE_ONE, main.as_deref()).unwrap()
    );
    // And typing in b now writes a text delta.
    let slide = b.slides()[0].id;
    let typed = edit(
        &mut b,
        serde_json::json!([{ "op": "insertText", "slide": slide, "shape": 3,
            "at": { "paragraph": 0, "offset": 4 }, "text": "!" }]),
    );
    assert!(
        matches!(
            text_changes(&typed).as_slice(),
            [TextChange {
                edit: TextEdit::Update { .. },
                ..
            }]
        ),
        "{typed:#?}"
    );
}

#[test]
fn moving_an_upgraded_shape_keeps_a_siblings_inline_body_out_of_the_edit() {
    let (base, mut a, mut b) = peers();
    a.upgrade_collab_layout().unwrap();
    b.apply_collab_changes(&a.collab_changes().unwrap())
        .unwrap();

    let slide = a.slides()[0].id;
    let moved = edit(
        &mut a,
        serde_json::json!([{ "op": "setTransform", "slide": slide, "shape": 2, "x": 20 }]),
    );
    let title = "/ppt/slides/slide1.xml|2";
    let subtitle = "/ppt/slides/slide1.xml|3";
    assert!(
        moved
            .iter()
            .filter_map(CollabChange::entry)
            .all(|c| c.container != container::SHAPES || c.key == title),
        "{moved:#?}"
    );
    assert!(text_changes(&moved).is_empty());
    assert_eq!(
        a.collab_entries().unwrap().get(container::SHAPES, subtitle),
        base.get(container::SHAPES, subtitle),
    );

    b.apply_collab_changes(&moved).unwrap();
    let typed = edit(
        &mut b,
        serde_json::json!([{ "op": "insertText", "slide": slide, "shape": 2,
            "at": { "paragraph": 0, "offset": 5 }, "text": " by B" }]),
    );
    a.apply_collab_changes(&typed).unwrap();
    // Undo the move's string-map write. Its previous value holds the
    // original inline seed, but B's independent rich-text delta still wins.
    a.apply_collab_changes(&[EntryChange {
        container: container::SHAPES.into(),
        key: title.into(),
        value: base.get(container::SHAPES, title).map(str::to_owned),
    }
    .into()])
        .unwrap();
    assert_eq!(texts(&mut a)[0], ["Title by B", "Body"]);
}

/// String-map changes keep their format-1 JSON, so peers on format 1 read
/// the same messages as before.
#[test]
fn entry_changes_keep_their_json() {
    let change: CollabChange = EntryChange {
        container: container::SHAPES.into(),
        key: "/ppt/slides/slide1.xml|2".into(),
        value: None,
    }
    .into();
    assert_eq!(
        serde_json::to_value(&change).unwrap(),
        serde_json::json!({ "container": "pptxShapes", "key": "/ppt/slides/slide1.xml|2", "value": null })
    );
    let parsed: CollabChange =
        serde_json::from_str(r#"{"container":"pptxMeta","key":"format","value":"1"}"#).unwrap();
    assert!(matches!(parsed, CollabChange::Entry(_)));
}

/// An upgrade not yet written stands when a format-1 change from another
/// peer comes in first.
#[test]
fn an_upgrade_survives_remote_changes_before_it_is_written() {
    let (_, mut a, mut b) = peers();
    let slide = b.slides()[1].id;
    let from_b = edit(
        &mut b,
        serde_json::json!([{ "op": "setText", "slide": slide, "shape": 2, "text": "From B" }]),
    );
    a.upgrade_collab_layout().unwrap();
    a.apply_collab_changes(&from_b).unwrap();
    assert_eq!(a.collab_layout(), Some(Layout::Text));
    let changes = a.collab_changes().unwrap();
    assert!(
        changes.contains(
            &EntryChange {
                container: container::META.into(),
                key: "format".into(),
                value: Some("2".into()),
            }
            .into()
        )
    );
    b.apply_collab_changes(&changes).unwrap();
    assert_eq!(texts(&mut b), [vec!["Title", "Body"], vec!["From B"]]);
    assert_eq!(a.collab_entries(), b.collab_entries());
}

/// A slide deleted after an upgrade but before it is written leaves
/// nothing of itself in the maps.
#[test]
fn a_slide_deleted_during_an_upgrade_is_removed_from_the_maps() {
    let (_, mut a, mut b) = peers();
    let slide = a.slides()[1].id;
    a.upgrade_collab_layout().unwrap();
    let changes = edit(
        &mut a,
        serde_json::json!([{ "op": "deleteSlide", "slide": slide }]),
    );
    let entries = a.collab_entries().unwrap();
    let gone = "/ppt/slides/slide2.xml";
    for container in [container::PARTS, container::SHAPES, container::SHAPE_ORDER] {
        assert!(
            !entries.keys(container).any(|k| k.starts_with(gone)),
            "{container} still holds {gone}"
        );
    }
    assert!(entries.text_keys(gone).next().is_none());
    b.apply_collab_changes(&changes).unwrap();
    assert_eq!(texts(&mut b), [vec!["Title", "Body"]]);
    assert_eq!(a.collab_entries(), b.collab_entries());
}

/// Concurrent edits can leave a shared text that the codec never writes:
/// empty, or without its final paragraph end. The body stays valid and
/// nobody owes a change for it.
#[test]
fn texts_left_odd_by_concurrent_edits_stay_valid_and_owe_nothing() {
    let (entries, mut a, _) = text_peers();
    let key = "/ppt/slides/slide1.xml|3|3";
    let mut empty = entries.text(key).unwrap().clone();
    empty.body.chars.clear();
    let mut unended = entries.text(key).unwrap().clone();
    unended.body.chars.pop();
    for (entry, expected) in [(empty, ""), (unended, "Body")] {
        a.apply_collab_changes(&[CollabChange::Text(TextChange {
            text: key.into(),
            edit: TextEdit::Set { entry },
        })])
        .unwrap();
        assert_eq!(texts(&mut a)[0][1], expected);
        assert_valid(&mut a);
        // An edit elsewhere on the slide writes only itself.
        let slide = a.slides()[0].id;
        let changes = edit(
            &mut a,
            serde_json::json!([{ "op": "insertText", "slide": slide, "shape": 2,
                "at": { "paragraph": 0, "offset": 0 }, "text": "x" }]),
        );
        let typed: Vec<&str> = text_changes(&changes)
            .iter()
            .map(|c| c.text.as_str())
            .collect();
        assert_eq!(typed, ["/ppt/slides/slide1.xml|2|2"], "{changes:#?}");
    }
}

/// A format-1 peer's shape write that lands after the room moved to format
/// 2 (sent before that peer saw the move) is read as written, and the next
/// edit of that shape shares its text again: last writer wins, as in
/// format 1, and nothing is left unreadable.
#[test]
fn a_late_format_one_write_after_an_upgrade_still_reads_and_heals() {
    let (base, mut a, mut old) = peers();
    let slide = old.slides()[0].id;
    let late = edit(
        &mut old,
        serde_json::json!([{ "op": "setText", "slide": slide, "shape": 2, "text": "Old" }]),
    );
    a.upgrade_collab_layout().unwrap();
    let upgrade = a.collab_changes().unwrap();
    a.apply_collab_changes(&late).unwrap();
    let mut entries = base;
    entries.apply(&upgrade).unwrap();
    entries.apply(&late).unwrap();
    let mut c = Presentation::from_entries(entries, 9).unwrap();
    assert_eq!(texts(&mut c)[0], ["Old", "Body"]);
    assert_eq!(texts(&mut a)[0], ["Old", "Body"]);
    assert_valid(&mut c);
    let moved = edit(
        &mut a,
        serde_json::json!([{ "op": "setTransform", "slide": slide, "shape": 3, "x": 20 }]),
    );
    assert!(text_changes(&moved).is_empty(), "{moved:#?}");
    c.apply_collab_changes(&moved).unwrap();
    assert_eq!(texts(&mut c)[0], ["Old", "Body"]);

    let healed = edit(
        &mut a,
        serde_json::json!([{ "op": "insertText", "slide": slide, "shape": 2,
            "at": { "paragraph": 0, "offset": 3 }, "text": "!" }]),
    );
    let shapes = a.collab_entries().unwrap();
    let title = shapes
        .get(container::SHAPES, "/ppt/slides/slide1.xml|2")
        .unwrap();
    assert!(!title.contains("<a:t>"), "{title}");
    assert!(healed.iter().any(|c| matches!(c, CollabChange::Text(_))));
    assert_eq!(texts(&mut a)[0], ["Old!", "Body"]);
}
