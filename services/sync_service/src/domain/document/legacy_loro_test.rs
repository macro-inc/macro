//! Documents written by the Loro versions this service and its clients ran
//! before, read by the current one. The fixtures in `legacy_loro/` are frozen:
//! `web-1.16.3-*` came from `loro-crdt` 1.16.3 and `server-1.17.1-*` from the
//! `loro` crate 1.17.1, each building the same document from two peers.
//! Never regenerate them with a newer Loro; add fixtures for new versions.
use loro::{LoroDoc, ToJson};
use serde_json::{Value, json};

struct Fixture {
    snapshot: &'static [u8],
    shallow_snapshot: &'static [u8],
    base_snapshot: &'static [u8],
    update_since_base: &'static [u8],
}

const WEB_1_16_3: Fixture = Fixture {
    snapshot: include_bytes!("legacy_loro/web-1.16.3.snapshot"),
    shallow_snapshot: include_bytes!("legacy_loro/web-1.16.3.shallow-snapshot"),
    base_snapshot: include_bytes!("legacy_loro/web-1.16.3-base.snapshot"),
    update_since_base: include_bytes!("legacy_loro/web-1.16.3-since-base.update"),
};

const SERVER_1_17_1: Fixture = Fixture {
    snapshot: include_bytes!("legacy_loro/server-1.17.1.snapshot"),
    shallow_snapshot: include_bytes!("legacy_loro/server-1.17.1.shallow-snapshot"),
    base_snapshot: include_bytes!("legacy_loro/server-1.17.1-base.snapshot"),
    update_since_base: include_bytes!("legacy_loro/server-1.17.1-since-base.update"),
};

const TEXT: &str = "98765432109876543210987654321098765432109876543210B quick brown fox 👍🏽 A";

fn expected_value() -> Value {
    json!({
        "root": {
            "title": "From B",
            "bytes": [1, 2, 255],
            "blocks": [
                {"type": "paragraph", "text": "block 2"},
                {"type": "paragraph", "text": "block 3"},
                {"type": "paragraph", "text": "block 4"},
                {"type": "paragraph", "text": "block 0"},
            ],
        },
        "text": TEXT,
        "tree": [{
            "id": "76@1",
            "parent": null,
            "index": 0,
            "fractional_index": "80",
            "meta": {},
            "children": [{
                "id": "77@1",
                "parent": "76@1",
                "index": 0,
                "fractional_index": "80",
                "meta": {"name": "child"},
                "children": [],
            }],
        }],
    })
}

fn expected_delta() -> Value {
    json!([
        {"insert": "98765432109876543210987654321098765432109876543210B "},
        {"insert": "quick", "attributes": {"bold": true}},
        {"insert": " "},
        {"insert": "brown", "attributes": {"comment": "c1"}},
        {"insert": " fox 👍🏽 A"},
    ])
}

fn assert_fixture_document(doc: &LoroDoc) {
    assert_eq!(doc.get_deep_value().to_json_value(), expected_value());
    assert_eq!(
        serde_json::to_value(doc.get_text("text").get_richtext_value()).unwrap(),
        expected_delta()
    );
}

fn assert_reads(fixture: &Fixture) {
    assert_fixture_document(&LoroDoc::from_snapshot(fixture.snapshot).unwrap());

    let shallow = LoroDoc::from_snapshot(fixture.shallow_snapshot).unwrap();
    assert!(shallow.is_shallow());
    assert_fixture_document(&shallow);

    let updated = LoroDoc::from_snapshot(fixture.base_snapshot).unwrap();
    updated.import(fixture.update_since_base).unwrap();
    assert_fixture_document(&updated);

    let batched = LoroDoc::new();
    batched
        .import_batch(&[
            fixture.base_snapshot.to_vec(),
            fixture.update_since_base.to_vec(),
        ])
        .unwrap();
    assert_fixture_document(&batched);
}

#[test]
fn reads_documents_written_by_loro_crdt_1_16_3() {
    assert_reads(&WEB_1_16_3);
}

#[test]
fn reads_documents_written_by_loro_1_17_1() {
    assert_reads(&SERVER_1_17_1);
}
