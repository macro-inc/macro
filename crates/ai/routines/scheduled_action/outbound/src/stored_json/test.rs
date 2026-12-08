use serde_json::json;

use super::without_nul;

#[test]
fn replaces_nul_in_nested_strings_and_keys() {
    let recorded = json!({
        "error": "step failed: \u{0}bad",
        "steps": [{"kind": "code", "output": {"text": "a\u{0}b", "k\u{0}ey": ["\u{0}"]}}],
        "count": 3,
    });
    assert_eq!(
        without_nul(recorded),
        json!({
            "error": "step failed: \u{FFFD}bad",
            "steps": [{"kind": "code", "output": {"text": "a\u{FFFD}b", "k\u{FFFD}ey": ["\u{FFFD}"]}}],
            "count": 3,
        })
    );
}

#[test]
fn a_replaced_key_never_joins_or_overwrites_another() {
    assert_eq!(
        without_nul(json!({"value": 1, "va\u{0}lue": 2})),
        json!({"value": 1, "va\u{FFFD}lue": 2})
    );
    // The key the run wrote as it is keeps its name.
    assert_eq!(
        without_nul(json!({"va\u{0}lue": 2, "va\u{FFFD}lue": 1})),
        json!({"va\u{FFFD}lue": 1, "va\u{FFFD}lue#2": 2})
    );
    // Two keys that replace to the same one both keep their values.
    let replaced =
        without_nul(json!({"\u{0}\u{FFFD}": 1, "\u{FFFD}\u{0}": 2, "\u{FFFD}\u{FFFD}#2": 3}));
    let fields = replaced.as_object().unwrap();
    assert_eq!(fields.len(), 3);
    assert_eq!(fields["\u{FFFD}\u{FFFD}#2"], 3);
    let mut moved = [&fields["\u{FFFD}\u{FFFD}"], &fields["\u{FFFD}\u{FFFD}#3"]];
    moved.sort_by_key(|value| value.as_i64());
    assert_eq!(moved, [&json!(1), &json!(2)]);
}

#[test]
fn leaves_json_without_nul_alone() {
    let recorded = json!({"error": null, "steps": [{"output": "escape text \\u0000"}]});
    assert_eq!(without_nul(recorded.clone()), recorded);
}
