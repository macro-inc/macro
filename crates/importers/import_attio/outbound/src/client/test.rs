//! The client over Attio's documented answers. Every fixture under
//! `fixtures/` is built from the field examples and required fields of
//! Attio's OpenAPI document (<https://api.attio.com/openapi/api>), page by
//! page as `wire.rs` cites them; none is a capture.

use super::*;
use crate::standin::AttioStandin;
use http::{HeaderMap, HeaderValue, StatusCode};
use import_attio_core::{AttioCode, DealOwner, MemberId, Money, StageId};
use integrations_core::mcp_runtime::Connectors;
use integrations_core::models::ApiResponse;
use std::sync::Mutex;
use strum::IntoEnumIterator;
use uuid::{Uuid, uuid};
use {integration_catalog::fake::FakeConnection, integration_catalog::fake::FakeConnectors};

mod connection;
mod paging;

/// The import job every read is audited as.
const JOB: &str = "job-1";

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@example.com").unwrap()
}

// Attio's documented answers, one per fixture file.
const SELF: &str = include_str!("fixtures/self.json");
const SELF_INACTIVE: &str = include_str!("fixtures/self_inactive.json");
const OBJECTS: &str = include_str!("fixtures/objects.json");
const OBJECTS_WITHOUT_DEALS: &str = include_str!("fixtures/objects_without_deals.json");
const WORKSPACE_MEMBERS: &str = include_str!("fixtures/workspace_members.json");
const DEAL_STAGES: &str = include_str!("fixtures/deal_stages.json");
const ATTRIBUTES_COMPANIES: &str = include_str!("fixtures/attributes_companies.json");
const ATTRIBUTES_PEOPLE: &str = include_str!("fixtures/attributes_people.json");
const ATTRIBUTES_DEALS: &str = include_str!("fixtures/attributes_deals.json");
const RECORDS_COMPANIES: &str = include_str!("fixtures/records_companies.json");
const RECORDS_PEOPLE: &str = include_str!("fixtures/records_people.json");
const RECORDS_DEALS: &str = include_str!("fixtures/records_deals.json");
const RATE_LIMITED: &str = include_str!("fixtures/rate_limited.json");
const NOT_FOUND: &str = include_str!("fixtures/not_found.json");
const FORBIDDEN: &str = include_str!("fixtures/forbidden.json");

fn ok(body: &str) -> ApiResponse {
    answer(StatusCode::OK, body)
}

fn answer(status: StatusCode, body: &str) -> ApiResponse {
    ApiResponse {
        status,
        headers: HeaderMap::new(),
        body: body.to_owned(),
    }
}

fn connected(responses: Vec<ApiResponse>) -> (FakeConnectors, Arc<Connectors>) {
    let fake = FakeConnectors::new()
        .with_catalog_app(ATTIO_APP)
        .with_connection(
            &user(),
            FakeConnection::app(ATTIO_APP).answering_in_turn(responses),
        );
    let service = Arc::new(fake.build());
    (fake, service)
}

fn connections(service: Arc<Connectors>) -> AttioApi<Connectors> {
    AttioApi::with_interval(service, Duration::ZERO)
}

/// Every answer of a whole workspace with deals, in the order it is read.
fn whole_workspace() -> Vec<ApiResponse> {
    [
        SELF,
        OBJECTS,
        WORKSPACE_MEMBERS,
        DEAL_STAGES,
        ATTRIBUTES_COMPANIES,
        ATTRIBUTES_PEOPLE,
        ATTRIBUTES_DEALS,
        RECORDS_COMPANIES,
        RECORDS_PEOPLE,
        RECORDS_DEALS,
    ]
    .into_iter()
    .map(ok)
    .collect()
}

#[test]
fn every_read_is_a_fixed_request_on_attios_api() {
    let reads = [
        AttioRead::Identify,
        AttioRead::Objects,
        AttioRead::WorkspaceMembers,
        AttioRead::DealStages,
    ]
    .into_iter()
    .chain(Object::iter().map(|object| AttioRead::Attributes {
        object,
        offset: 100,
    }))
    .chain(Object::iter().map(|object| AttioRead::Records {
        object,
        bound: RecordBound::After("2023-01-01T15:00:00Z".parse().unwrap()),
    }));
    for read in reads {
        let url = read.url().unwrap();
        assert!(url.starts_with("https://api.attio.com/v2/"), "{url}");
        match read {
            AttioRead::Records { object, .. } => {
                assert_eq!(read.method(), Method::POST);
                assert_eq!(
                    url,
                    format!("https://api.attio.com/v2/objects/{object}/records/query")
                );
                assert_eq!(
                    read.body(),
                    Some(serde_json::json!({
                        "limit": 500,
                        "sorts": [{ "direction": "asc", "attribute": "created_at" }],
                        "filter": {
                            "created_at": { "$gt": "2023-01-01T15:00:00.000000000Z" }
                        },
                    }))
                );
            }
            _ => {
                assert_eq!(read.method(), Method::GET);
                assert_eq!(read.body(), None);
            }
        }
    }
    assert_eq!(
        AttioRead::Records {
            object: Object::Deals,
            bound: RecordBound::First,
        }
        .body(),
        Some(serde_json::json!({
            "limit": 500,
            "sorts": [{ "direction": "asc", "attribute": "created_at" }],
        }))
    );
    assert_eq!(
        AttioRead::Records {
            object: Object::Deals,
            bound: RecordBound::At("2023-01-01T15:00:00Z".parse().unwrap()),
        }
        .body(),
        Some(serde_json::json!({
            "limit": 2000,
            "sorts": [{ "direction": "asc", "attribute": "created_at" }],
            "filter": { "created_at": { "$eq": "2023-01-01T15:00:00.000000000Z" } },
        }))
    );
    assert_eq!(
        AttioRead::DealStages.url().unwrap(),
        "https://api.attio.com/v2/objects/deals/attributes/stage/statuses?show_archived=true"
    );
    assert_eq!(
        AttioRead::Attributes {
            object: Object::People,
            offset: 0
        }
        .url()
        .unwrap(),
        "https://api.attio.com/v2/objects/people/attributes?show_archived=true&limit=100&offset=0"
    );
}

#[tokio::test(start_paused = true)]
async fn reads_a_whole_workspace() {
    let (fake, service) = connected(whole_workspace());
    let seen = Mutex::new(Vec::new());
    let inventory = connections(service)
        .inventory(&user(), "job", &|progress| {
            seen.lock().unwrap().push(progress)
        })
        .await
        .unwrap();

    assert_eq!(
        inventory.workspace,
        Workspace {
            id: uuid!("14beef7a-99f7-4534-a87e-70b564330a4c"),
            slug: "salarya".into(),
        }
    );
    assert_eq!(
        inventory.members,
        vec![
            Member {
                id: MemberId(uuid!("50cf242c-7fa3-4cad-87d0-75b1af71c57b")),
                email: "sam.sample@example.org".into(),
            },
            Member {
                id: MemberId(uuid!("50cf242c-7fa3-4cad-87d0-75b1af71c502")),
                email: "ada@example.com".into(),
            },
        ]
    );
    // Attio's order, archived kept so deals in them resolve.
    assert_eq!(
        inventory
            .stages
            .iter()
            .map(|stage| (
                stage.title.as_str(),
                stage.celebration_enabled,
                stage.archived
            ))
            .collect::<Vec<_>>(),
        [
            ("Lead", false, false),
            ("In Progress", false, false),
            ("Won 🎉", true, false),
            ("Lost", false, false),
            ("Stalled", false, true),
        ]
    );

    let attio = RecordId(uuid!("891dcbfc-9141-415d-9b2a-2238a6cc0101"));
    assert_eq!(
        inventory.companies,
        vec![
            Company {
                id: attio,
                url: Some(
                    "https://app.attio.com/salarya/company/891dcbfc-9141-415d-9b2a-2238a6cc0101"
                        .into(),
                ),
                name: Some("Attio".into()),
                domains: vec!["app.attio.com".into(), "attio.com".into()],
            },
            // A value with `active_until` set is history, not the name.
            Company {
                id: RecordId(uuid!("891dcbfc-9141-415d-9b2a-2238a6cc0102")),
                url: Some(
                    "https://app.attio.com/salarya/company/891dcbfc-9141-415d-9b2a-2238a6cc0102"
                        .into(),
                ),
                name: Some("Apple".into()),
                domains: vec![],
            },
        ]
    );
    assert_eq!(
        inventory.people,
        vec![
            Person {
                id: RecordId(uuid!("891dcbfc-9141-415d-9b2a-2238a6cc012d")),
                url: Some(
                    "https://app.attio.com/salarya/person/891dcbfc-9141-415d-9b2a-2238a6cc012d"
                        .into(),
                ),
                full_name: Some("Ada Lovelace".into()),
                first_name: Some("Ada".into()),
                last_name: Some("Lovelace".into()),
                emails: vec!["ada@example.org".into(), "ada@example.com".into()],
                company: Some(attio),
            },
            Person {
                id: RecordId(uuid!("891dcbfc-9141-415d-9b2a-2238a6cc0202")),
                url: Some(
                    "https://app.attio.com/salarya/person/891dcbfc-9141-415d-9b2a-2238a6cc0202"
                        .into(),
                ),
                full_name: None,
                first_name: Some("Grace".into()),
                last_name: None,
                emails: vec![],
                company: None,
            },
        ]
    );
    assert_eq!(
        inventory.deals,
        vec![
            Deal {
                id: RecordId(uuid!("891dcbfc-9141-415d-9b2a-2238a6cc0301")),
                url: Some(
                    "https://app.attio.com/salarya/deal/891dcbfc-9141-415d-9b2a-2238a6cc0301"
                        .into(),
                ),
                name: Some("Enterprise plan".into()),
                stage: Some(StageId(uuid!("11f07f01-c10f-4e05-a522-33e050bc5203"))),
                value: Some(Money {
                    amount: 99.0,
                    currency: Some("USD".into()),
                }),
                owner: Some(DealOwner::Member(MemberId(uuid!(
                    "50cf242c-7fa3-4cad-87d0-75b1af71c57b"
                )))),
                company: Some(attio),
                people: vec![RecordId(uuid!("891dcbfc-9141-415d-9b2a-2238a6cc012d"))],
            },
            // An API token owns it: no member to match, which the plan reports.
            Deal {
                id: RecordId(uuid!("891dcbfc-9141-415d-9b2a-2238a6cc0302")),
                url: Some(
                    "https://app.attio.com/salarya/deal/891dcbfc-9141-415d-9b2a-2238a6cc0302"
                        .into(),
                ),
                name: Some("Pilot".into()),
                stage: Some(StageId(uuid!("11f07f01-c10f-4e05-a522-33e050bc5205"))),
                value: None,
                owner: Some(DealOwner::NotAMember),
                company: None,
                people: vec![],
            },
        ]
    );
    assert_eq!(
        inventory.custom_attributes,
        vec![
            CustomAttributes {
                object: Object::Companies,
                slugs: vec!["tier".into()],
            },
            CustomAttributes {
                object: Object::Deals,
                slugs: vec!["region".into()],
            },
        ]
    );
    assert!(inventory.warnings.is_empty(), "{:?}", inventory.warnings);
    assert_eq!(
        seen.lock().unwrap().last().copied(),
        Some(ReadProgress {
            companies: 2,
            people: 2,
            deals: 2,
        })
    );

    let calls = fake.api_calls();
    assert_eq!(calls.len(), 10);
    assert!(
        calls
            .iter()
            .all(|call| call.url.starts_with("https://api.attio.com/v2/")),
        "{calls:?}"
    );
    let records: Vec<_> = calls
        .iter()
        .filter(|call| call.method == Method::POST)
        .map(|call| (call.url.as_str(), call.body.clone()))
        .collect();
    assert_eq!(
        records,
        [
            "https://api.attio.com/v2/objects/companies/records/query",
            "https://api.attio.com/v2/objects/people/records/query",
            "https://api.attio.com/v2/objects/deals/records/query",
        ]
        .map(|url| {
            (
                url,
                Some(serde_json::json!({
                    "limit": 500,
                    "sorts": [{ "direction": "asc", "attribute": "created_at" }],
                })),
            )
        })
    );
}

#[tokio::test(start_paused = true)]
async fn without_deals_companies_and_people_still_read_and_deals_are_never_asked_for() {
    let (fake, service) = connected(
        [
            SELF,
            OBJECTS_WITHOUT_DEALS,
            WORKSPACE_MEMBERS,
            ATTRIBUTES_COMPANIES,
            ATTRIBUTES_PEOPLE,
            RECORDS_COMPANIES,
            RECORDS_PEOPLE,
        ]
        .into_iter()
        .map(ok)
        .collect(),
    );
    let inventory = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await
        .unwrap();

    assert!(inventory.deals.is_empty());
    assert!(inventory.stages.is_empty());
    assert_eq!(inventory.companies.len(), 2);
    assert_eq!(inventory.people.len(), 2);
    assert_eq!(inventory.warnings.len(), 1, "{:?}", inventory.warnings);
    assert!(
        fake.api_calls()
            .iter()
            .all(|call| !call.url.contains("/deals")),
        "{:?}",
        fake.api_calls()
    );
}

#[tokio::test(start_paused = true)]
async fn deal_stages_not_found_while_deals_are_still_listed_fails_the_read() {
    let (_, service) = connected(vec![
        ok(SELF),
        ok(OBJECTS),
        ok(WORKSPACE_MEMBERS),
        answer(StatusCode::NOT_FOUND, NOT_FOUND),
        ok(OBJECTS),
    ]);
    let error = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::DealStagesNotFound), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn deal_stages_not_found_and_deals_gone_from_a_fresh_listing_read_as_deals_off() {
    let (fake, service) = connected(vec![
        ok(SELF),
        ok(OBJECTS),
        ok(WORKSPACE_MEMBERS),
        answer(StatusCode::NOT_FOUND, NOT_FOUND),
        ok(OBJECTS_WITHOUT_DEALS),
        ok(ATTRIBUTES_COMPANIES),
        ok(ATTRIBUTES_PEOPLE),
        ok(RECORDS_COMPANIES),
        ok(RECORDS_PEOPLE),
    ]);
    let inventory = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await
        .unwrap();

    assert!(inventory.deals.is_empty());
    assert_eq!(inventory.warnings.len(), 1);
    assert_eq!(fake.api_calls().len(), 9);
}

#[tokio::test(start_paused = true)]
async fn a_member_without_the_required_email_fails_the_read() {
    let mut members: serde_json::Value = serde_json::from_str(WORKSPACE_MEMBERS).unwrap();
    members["data"][0]
        .as_object_mut()
        .unwrap()
        .remove("email_address");
    let (_, service) = connected(vec![
        ok(SELF),
        ok(OBJECTS),
        answer(StatusCode::OK, &members.to_string()),
    ]);
    let error = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::Decode(_)), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn a_record_without_values_fails_the_read() {
    let mut companies: serde_json::Value = serde_json::from_str(RECORDS_COMPANIES).unwrap();
    companies["data"][0]
        .as_object_mut()
        .unwrap()
        .remove("values");
    let (_, service) = connected(vec![
        ok(SELF),
        ok(OBJECTS_WITHOUT_DEALS),
        ok(WORKSPACE_MEMBERS),
        ok(ATTRIBUTES_COMPANIES),
        ok(ATTRIBUTES_PEOPLE),
        answer(StatusCode::OK, &companies.to_string()),
    ]);
    let error = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::Decode(_)), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn an_unreadable_value_warns_by_id_and_slug_only() {
    let mut companies: serde_json::Value = serde_json::from_str(RECORDS_COMPANIES).unwrap();
    companies["data"][0]["values"]["domains"][0]
        .as_object_mut()
        .unwrap()
        .remove("domain");
    let (_, service) = connected(vec![
        ok(SELF),
        ok(OBJECTS_WITHOUT_DEALS),
        ok(WORKSPACE_MEMBERS),
        ok(ATTRIBUTES_COMPANIES),
        ok(ATTRIBUTES_PEOPLE),
        answer(StatusCode::OK, &companies.to_string()),
        ok(RECORDS_PEOPLE),
    ]);
    let inventory = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await
        .unwrap();

    assert_eq!(inventory.companies[0].domains, ["attio.com"]);
    assert!(
        inventory.warnings.iter().any(|warning| warning
            == "Attio company 891dcbfc-9141-415d-9b2a-2238a6cc0101: an unreadable domains value was skipped."),
        "{:?}",
        inventory.warnings
    );
    assert!(
        inventory
            .warnings
            .iter()
            .all(|warning| !warning.contains("attio.com")),
        "{:?}",
        inventory.warnings
    );
}

/// Read the documented workspace without deals, with its companies answer
/// changed by `edit`.
async fn read_companies(
    edit: impl FnOnce(&mut serde_json::Value),
) -> Result<Inventory, AttioError> {
    let mut companies: serde_json::Value = serde_json::from_str(RECORDS_COMPANIES).unwrap();
    edit(&mut companies);
    let (_, service) = connected(vec![
        ok(SELF),
        ok(OBJECTS_WITHOUT_DEALS),
        ok(WORKSPACE_MEMBERS),
        ok(ATTRIBUTES_COMPANIES),
        ok(ATTRIBUTES_PEOPLE),
        answer(StatusCode::OK, &companies.to_string()),
        ok(RECORDS_PEOPLE),
    ]);
    connections(service)
        .inventory(&user(), "job", &|_| {})
        .await
}

const NAME_LEFT_EMPTY: &str =
    "Attio company 891dcbfc-9141-415d-9b2a-2238a6cc0101: an unreadable name value was skipped.";

#[tokio::test(start_paused = true)]
async fn a_value_missing_its_required_activity_fields_is_left_empty_with_a_warning() {
    for missing in ["active_from", "active_until", "attribute_type"] {
        let inventory = read_companies(|companies| {
            companies["data"][0]["values"]["name"][0]
                .as_object_mut()
                .unwrap()
                .remove(missing);
        })
        .await
        .unwrap();

        assert_eq!(inventory.companies[0].name, None, "without {missing}");
        assert!(
            inventory
                .warnings
                .iter()
                .any(|warning| warning == NAME_LEFT_EMPTY),
            "without {missing}: {:?}",
            inventory.warnings
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_value_with_an_unparseable_active_from_or_another_type_is_left_empty() {
    for (field, value) in [("active_from", "yesterday"), ("attribute_type", "number")] {
        let inventory = read_companies(|companies| {
            companies["data"][0]["values"]["name"][0][field] = value.into();
        })
        .await
        .unwrap();

        assert_eq!(inventory.companies[0].name, None, "{field} {value}");
        assert!(
            inventory
                .warnings
                .iter()
                .any(|warning| warning == NAME_LEFT_EMPTY),
            "{field} {value}: {:?}",
            inventory.warnings
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_record_from_another_workspace_or_object_fails_the_read() {
    for field in ["workspace_id", "object_id"] {
        let error = read_companies(|companies| {
            companies["data"][0]["id"][field] = Uuid::from_u128(7).to_string().into();
        })
        .await
        .unwrap_err();

        assert!(matches!(error, AttioError::Decode(_)), "{field}: {error:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn an_object_listing_entry_without_api_slug_fails_the_read() {
    let mut objects: serde_json::Value = serde_json::from_str(OBJECTS).unwrap();
    objects["data"][0]
        .as_object_mut()
        .unwrap()
        .remove("api_slug");
    let mut responses = whole_workspace();
    responses[1] = answer(StatusCode::OK, &objects.to_string());
    let (_, service) = connected(responses);
    let error = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::Decode(_)), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn a_deal_owned_by_an_api_token_has_an_owner_who_is_not_a_member() {
    let mut deals: serde_json::Value = serde_json::from_str(RECORDS_DEALS).unwrap();
    deals["data"][0]["values"]["owner"][0]["referenced_actor_type"] = "api-token".into();
    let mut responses = whole_workspace();
    responses[9] = answer(StatusCode::OK, &deals.to_string());
    let (_, service) = connected(responses);
    let inventory = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await
        .unwrap();

    assert_eq!(inventory.deals[0].owner, Some(DealOwner::NotAMember));
}

#[tokio::test(start_paused = true)]
async fn a_record_link_that_is_not_an_https_attio_page_is_not_carried() {
    let inventory = read_companies(|companies| {
        companies["data"][0]["web_url"] = "http://app.attio.com/salarya/company/x".into();
        companies["data"][1]["web_url"] = "https://elsewhere.example/company/x".into();
    })
    .await
    .unwrap();

    assert_eq!(inventory.companies[0].url, None);
    assert_eq!(inventory.companies[1].url, None);
}

/// The documented workspace with the first deal's owner value changed by
/// `edit`.
async fn read_with_owner(
    edit: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>),
) -> Inventory {
    let mut deals: serde_json::Value = serde_json::from_str(RECORDS_DEALS).unwrap();
    edit(
        deals["data"][0]["values"]["owner"][0]
            .as_object_mut()
            .unwrap(),
    );
    let mut responses = whole_workspace();
    responses[9] = answer(StatusCode::OK, &deals.to_string());
    let (_, service) = connected(responses);
    connections(service)
        .inventory(&user(), "job", &|_| {})
        .await
        .unwrap()
}

#[tokio::test(start_paused = true)]
async fn an_owner_missing_its_required_actor_id_is_unreadable_but_a_null_one_is_nobody() {
    let missing = read_with_owner(|owner| {
        owner.remove("referenced_actor_id");
    })
    .await;
    assert_eq!(missing.deals[0].owner, None);
    assert!(
        missing
            .warnings
            .iter()
            .any(|warning| warning.contains("an unreadable owner value was skipped")),
        "{:?}",
        missing.warnings
    );

    let null = read_with_owner(|owner| {
        owner.insert("referenced_actor_id".into(), serde_json::Value::Null);
    })
    .await;
    assert_eq!(null.deals[0].owner, Some(DealOwner::NotAMember));
}

#[tokio::test(start_paused = true)]
async fn a_deal_owned_by_an_app_has_an_owner_who_is_not_a_member() {
    let inventory = read_with_owner(|owner| {
        owner.insert("referenced_actor_type".into(), "app".into());
    })
    .await;

    assert_eq!(inventory.deals[0].owner, Some(DealOwner::NotAMember));
    assert!(
        inventory
            .warnings
            .iter()
            .all(|warning| !warning.contains("owner value")),
        "{:?}",
        inventory.warnings
    );
}
