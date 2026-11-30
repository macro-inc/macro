use serde_json::json;

use super::without_nul;

#[test]
fn strips_nul_from_nested_strings_and_keys() {
    let recorded = json!({
        "error": "step failed: \u{0}bad",
        "steps": [{"kind": "code", "output": {"text": "a\u{0}b", "k\u{0}ey": ["\u{0}"]}}],
        "count": 3,
    });
    assert_eq!(
        without_nul(recorded),
        json!({
            "error": "step failed: bad",
            "steps": [{"kind": "code", "output": {"text": "ab", "key": [""]}}],
            "count": 3,
        })
    );
}

#[test]
fn leaves_json_without_nul_alone() {
    let recorded = json!({"error": null, "steps": [{"output": "escape text \\u0000"}]});
    assert_eq!(without_nul(recorded.clone()), recorded);
}
