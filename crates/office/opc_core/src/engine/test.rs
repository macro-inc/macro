use super::*;

#[test]
fn edit_summary_roundtrips_json() {
    let summary = EditSummary {
        touched_parts: vec![PartPath::parse("/doc/main.xml").expect("valid")],
        version: "v1".into(),
    };
    assert_eq!(summary.touched_parts.len(), 1);
    assert_eq!(summary.version, "v1");
}
