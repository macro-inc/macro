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

/// The team and the source are both part of a request: the same object key
/// asks for another record in another team or from another source.
#[test]
fn a_crm_create_request_separates_teams_and_sources() {
    let team = Uuid::parse_str("0190f5e0-0000-7000-8000-000000000001").unwrap();
    let other_team = Uuid::parse_str("0190f5e0-0000-7000-8000-000000000002").unwrap();
    let key = "248109388:company:13";

    let ours = CrmCreateRequest::for_object(team, ImportSource::Hubspot, key);
    let again = CrmCreateRequest::for_object(team, ImportSource::Hubspot, key);
    let theirs = CrmCreateRequest::for_object(other_team, ImportSource::Hubspot, key);
    let other_source = CrmCreateRequest::for_object(team, ImportSource::Linear, key);

    assert_eq!(ours, again);
    assert_eq!(ours.as_uuid().get_version_num(), 5);
    assert_ne!(ours.as_uuid(), theirs.as_uuid());
    assert_ne!(ours.as_uuid(), other_source.as_uuid());
    assert_eq!(
        theirs.as_uuid().to_string(),
        Uuid::new_v5(&other_team, b"hubspot:248109388:company:13").to_string()
    );
}
