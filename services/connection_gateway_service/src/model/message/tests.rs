use super::*;

#[test]
fn a_span_records_an_id_only_if_it_is_a_uuid() {
    let id = uuid::Uuid::now_v7().to_string();
    assert_eq!(
        uuid_field(&id).map(|field| format!("{field:?}")),
        Some(id),
        "a minted id is recorded as stored"
    );
    for free_text in ["user@example.com", "gateway-a", ""] {
        assert!(
            uuid_field(free_text).is_none(),
            "{free_text:?} is not recorded"
        );
    }
}
