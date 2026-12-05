use super::*;
use uuid::Uuid;

#[test]
fn a_thread_id_is_its_uuid_string_on_the_wire() {
    let id = ThreadId::from_uuid(Uuid::from_u128(0x7ea));
    let json = serde_json::to_string(&id).unwrap();
    assert_eq!(json, r#""00000000-0000-0000-0000-0000000007ea""#);
    assert_eq!(serde_json::from_str::<ThreadId>(&json).unwrap(), id);
}

#[cfg(feature = "schema")]
#[test]
fn the_openapi_schema_is_a_documented_uuid_string() {
    use utoipa::{PartialSchema, ToSchema};

    assert_eq!(<ThreadId as ToSchema>::name(), "ThreadId");
    assert_eq!(
        serde_json::to_string(&<ThreadId as PartialSchema>::schema()).unwrap(),
        r#"{"type":"string","format":"uuid","description":"The id of a message thread: the id of the message its replies answer."}"#
    );
}
