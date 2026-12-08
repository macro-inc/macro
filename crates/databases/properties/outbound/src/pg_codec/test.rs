use super::*;

#[test]
fn entity_storage_encoding_retains_the_canonical_labels_and_values() {
    for value in [
        EntityType::CalendarEvent,
        EntityType::CallRecord,
        EntityType::Channel,
        EntityType::Chat,
        EntityType::Company,
        EntityType::DatabaseRow,
        EntityType::Contact,
        EntityType::Document,
        EntityType::Initiative,
        EntityType::Project,
        EntityType::Task,
        EntityType::Thread,
        EntityType::User,
    ] {
        let canonical = serde_json::to_value(value).unwrap();
        let label = canonical.as_str().unwrap();
        let codec = PgEntityType(value);
        let mut buffer = PgArgumentBuffer::default();
        let null = <PgEntityType as Encode<Postgres>>::encode_by_ref(&codec, &mut buffer).unwrap();
        assert!(!null.is_null());
        assert_eq!(&buffer[..], label.as_bytes());
        assert_eq!(
            <PgEntityType as Encode<Postgres>>::size_hint(&codec),
            <&str as Encode<Postgres>>::size_hint(&label)
        );
        assert_eq!(
            EntityType::from(PgEntityType::from_label(label).unwrap()),
            value
        );
    }
}

#[test]
fn data_storage_encoding_retains_the_canonical_labels_and_values() {
    for value in [
        DataType::Boolean,
        DataType::Date,
        DataType::DateRange,
        DataType::Number,
        DataType::String,
        DataType::SelectNumber,
        DataType::SelectString,
        DataType::Tag,
        DataType::Entity,
        DataType::Link,
    ] {
        let canonical = serde_json::to_value(value).unwrap();
        let label = canonical.as_str().unwrap();
        let codec = PgDataType(value);
        let mut buffer = PgArgumentBuffer::default();
        let null = <PgDataType as Encode<Postgres>>::encode_by_ref(&codec, &mut buffer).unwrap();
        assert!(!null.is_null());
        assert_eq!(&buffer[..], label.as_bytes());
        assert_eq!(
            <PgDataType as Encode<Postgres>>::size_hint(&codec),
            <&str as Encode<Postgres>>::size_hint(&label)
        );
        assert_eq!(
            DataType::from(PgDataType::from_label(label).unwrap()),
            value
        );
    }
}

#[test]
fn database_decode_does_not_use_the_permissive_domain_parser() {
    assert_eq!(
        "document".parse::<EntityType>().unwrap(),
        EntityType::Document
    );
    assert_eq!(
        PgEntityType::from_label("document")
            .unwrap_err()
            .to_string(),
        "invalid value \"document\" for enum EntityType"
    );
    assert_eq!(
        PgEntityType::from_label("UNKNOWN").unwrap_err().to_string(),
        "invalid value \"UNKNOWN\" for enum EntityType"
    );
    assert_eq!(
        PgDataType::from_label("tag").unwrap_err().to_string(),
        "invalid value \"tag\" for enum DataType"
    );
    assert_eq!(
        PgDataType::from_label("UNKNOWN").unwrap_err().to_string(),
        "invalid value \"UNKNOWN\" for enum DataType"
    );
}

#[test]
fn storage_wrappers_preserve_scalar_and_array_type_identity() {
    assert_eq!(
        <PgEntityType as Type<Postgres>>::type_info(),
        PgTypeInfo::with_name("property_entity_type")
    );
    assert_eq!(
        <Vec<PgEntityType> as Type<Postgres>>::type_info(),
        PgTypeInfo::array_of("property_entity_type")
    );
    assert_eq!(
        <PgDataType as Type<Postgres>>::type_info(),
        PgTypeInfo::with_name("property_data_type")
    );
    assert_eq!(
        <Vec<PgDataType> as Type<Postgres>>::type_info(),
        PgTypeInfo::array_of("property_data_type")
    );
}

#[test]
fn absent_values_stay_null_without_an_enum_payload() {
    let mut entity = PgArgumentBuffer::default();
    let null =
        <Option<PgEntityType> as Encode<Postgres>>::encode_by_ref(&None, &mut entity).unwrap();
    assert!(null.is_null());
    assert!(entity.is_empty());

    let mut data = PgArgumentBuffer::default();
    let null = <Option<PgDataType> as Encode<Postgres>>::encode_by_ref(&None, &mut data).unwrap();
    assert!(null.is_null());
    assert!(data.is_empty());
}
