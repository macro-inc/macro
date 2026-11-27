use super::*;

#[test]
fn stream_key_keeps_colons_inside_the_entity_id() {
    let stream = StreamId::try_from("chat:namespace:entity:stream".to_owned()).unwrap();

    assert_eq!(stream.entity_type, EntityType::Chat);
    assert_eq!(stream.entity_id, "namespace:entity");
    assert_eq!(stream.stream_id, "stream");
    assert_eq!(stream.to_string(), "chat:namespace:entity:stream");
}

#[test]
fn stream_key_requires_an_entity_kind_and_two_separators() {
    assert!(StreamId::try_from("unknown:entity:stream".to_owned()).is_err());
    assert!(StreamId::try_from("chat:entity".to_owned()).is_err());
}
