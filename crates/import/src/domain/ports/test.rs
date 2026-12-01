use super::*;
use crate::domain::models::ImportSource;

/// CRM keeps a receipt per request id, forever: a changed derivation would
/// strand every receipt made before and duplicate records on the next import.
#[test]
fn a_crm_create_request_id_is_pinned() {
    let team = Uuid::parse_str("0190f5e0-0000-7000-8000-000000000001").unwrap();

    let pipeline =
        CrmCreateRequest::for_object(team, ImportSource::Hubspot, "248109388:pipeline:default");
    let company = CrmCreateRequest::for_object(team, ImportSource::Hubspot, "248109388:company:13");

    assert_eq!(pipeline.team(), team);
    assert_eq!(
        pipeline.as_uuid().to_string(),
        "883affba-452d-526e-b867-9d2bb2372a74"
    );
    assert_eq!(
        company.as_uuid().to_string(),
        "6ead50ed-da11-5eb0-9ae8-85a6e64d5dd2"
    );
}
