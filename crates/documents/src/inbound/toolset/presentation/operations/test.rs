use super::*;
use crate::inbound::toolset::presentation::EditPresentation;
use ai_toolset::schema::generate_validated_input_schema;

fn edit_schema() -> Value {
    generate_validated_input_schema::<EditPresentation>()
        .unwrap()
        .schema
        .as_value()
        .clone()
}

#[test]
fn the_schema_shows_core_operations_in_full_and_names_the_rest() {
    let schema = edit_schema();
    let shown = variants(&schema["properties"]["operations"]).unwrap();
    let full: Vec<&str> = shown
        .iter()
        .filter(|v| v["properties"].get(FIELDS).is_none())
        .filter_map(op_name)
        .collect();
    assert_eq!(full.len(), CORE_OPERATIONS.len(), "{full:?}");
    let named = shown
        .iter()
        .find(|v| v["properties"].get(FIELDS).is_some())
        .expect("an entry for the other operations");
    let names: Vec<&str> = named["properties"]["op"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(names.contains(&"cropPicture") && names.contains(&"editSmartArt"));
    assert_eq!(full.len() + names.len(), OPERATION_SCHEMAS.len());
    // The point: most of each turn's prompt was the full schema.
    let size = serde_json::to_string(&schema).unwrap().len();
    assert!(size < 50_000, "{size}");
}

#[test]
fn named_operations_read_their_fields_from_a_string() {
    let call: EditPresentation = serde_json::from_value(json!({
        "documentId": "019fd3b9-3c6c-7c05-89c2-a27f01218140",
        "operations": [
            {"op": "cropPicture", "fields": "{\"slide\": 256, \"shape\": 3, \"left\": 0.1}"},
            {"op": "setText", "slide": 256, "shape": 2, "text": "Title"}
        ]
    }))
    .unwrap();
    assert!(matches!(
        call.operations[0],
        EditOp::CropPicture {
            slide: 256,
            shape: 3,
            ..
        }
    ));
    assert!(matches!(call.operations[1], EditOp::SetText { .. }));
}

#[test]
fn bad_fields_name_the_operation() {
    let error = serde_json::from_value::<EditPresentation>(json!({
        "documentId": "019fd3b9-3c6c-7c05-89c2-a27f01218140",
        "operations": [{"op": "cropPicture", "fields": "not json"}]
    }))
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("cropPicture: `fields` must be a JSON object"),
        "{error}"
    );
}

#[test]
fn describe_returns_the_full_operation_schemas() {
    let described = describe(&["cropPicture".to_owned(), "nope".to_owned()]);
    let crop = &described.operations["cropPicture"];
    assert!(crop["properties"].get("left").is_some(), "{crop}");
    assert_eq!(described.unknown, vec!["nope".to_owned()]);
}
