use super::*;

#[test]
fn capture_keeps_blank_date_pins_but_excludes_read_only_metadata() {
    let writable = CapturedProperty {
        id: SystemPropertyKey::START_DATE_UUID,
        multi: false,
        metadata: false,
        data_type: models_properties::DataType::Date,
        owner: models_properties::PropertyOwner::System,
        value: None,
    };
    let metadata = CapturedProperty {
        id: Uuid::from_u128(1),
        metadata: true,
        ..writable.clone()
    };
    let (ids, defaults) = values(&[writable, metadata], true);
    assert_eq!(ids, vec![SystemPropertyKey::START_DATE_UUID]);
    assert!(defaults.is_empty());
}
