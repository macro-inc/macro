//! The client over Attio's documented answers. Every fixture under
//! `fixtures/` is built from the field examples and required fields of
//! Attio's OpenAPI document (<https://api.attio.com/openapi/api>), page by
//! page as `wire.rs` cites them; none is a capture.

use super::*;
use crate::domain::{AttioCode, DealOwner, MemberId, Money, StageId};
use crate::standin::AttioStandin;
use connectors::fake::{FakeConnection, FakeConnectors};
use connectors::{ApiResponse, Connectors};
use http::{HeaderMap, HeaderValue, StatusCode};
use std::sync::Mutex;
use strum::IntoEnumIterator;
use uuid::Uuid;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@example.com").unwrap()
}

fn fixture(name: &str) -> &'static str {
    match name {
        "self" => include_str!("fixtures/self.json"),
        "self_inactive" => include_str!("fixtures/self_inactive.json"),
        "objects" => include_str!("fixtures/objects.json"),
        "objects_without_deals" => include_str!("fixtures/objects_without_deals.json"),
        "workspace_members" => include_str!("fixtures/workspace_members.json"),
        "deal_stages" => include_str!("fixtures/deal_stages.json"),
        "attributes_companies" => include_str!("fixtures/attributes_companies.json"),
        "attributes_people" => include_str!("fixtures/attributes_people.json"),
        "attributes_deals" => include_str!("fixtures/attributes_deals.json"),
        "records_companies" => include_str!("fixtures/records_companies.json"),
        "records_people" => include_str!("fixtures/records_people.json"),
        "records_deals" => include_str!("fixtures/records_deals.json"),
        "rate_limited" => include_str!("fixtures/rate_limited.json"),
        "not_found" => include_str!("fixtures/not_found.json"),
        "forbidden" => include_str!("fixtures/forbidden.json"),
        other => panic!("no fixture {other}"),
    }
}

fn ok(name: &str) -> ApiResponse {
    answer(StatusCode::OK, fixture(name))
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
        "self",
        "objects",
        "workspace_members",
        "deal_stages",
        "attributes_companies",
        "attributes_people",
        "attributes_deals",
        "records_companies",
        "records_people",
        "records_deals",
    ]
    .into_iter()
    .map(ok)
    .collect()
}

fn uuid(value: &str) -> Uuid {
    Uuid::parse_str(value).unwrap()
}

fn record(value: &str) -> RecordId {
    RecordId(uuid(value))
}

/// A records page of `count` copies of the first documented company, each
/// with its own id.
fn company_page(first: u128, count: u32) -> ApiResponse {
    let template: serde_json::Value = serde_json::from_str(fixture("records_companies")).unwrap();
    let company = template["data"][0].clone();
    let data: Vec<serde_json::Value> = (0..u128::from(count))
        .map(|n| {
            let mut company = company.clone();
            company["id"]["record_id"] = Uuid::from_u128(first + n).to_string().into();
            company
        })
        .collect();
    answer(
        StatusCode::OK,
        &serde_json::json!({ "data": data }).to_string(),
    )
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
        since: Some("2023-01-01T15:00:00Z".parse().unwrap()),
        offset: 500,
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
                        "offset": 500,
                        "sorts": [{ "direction": "asc", "attribute": "created_at" }],
                        "filter": {
                            "created_at": { "$gte": "2023-01-01T15:00:00.000000000Z" }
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
            since: None,
            offset: 0,
        }
        .body(),
        Some(serde_json::json!({
            "limit": 500,
            "offset": 0,
            "sorts": [{ "direction": "asc", "attribute": "created_at" }],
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
        "https://api.attio.com/v2/objects/people/attributes?limit=100&offset=0"
    );
}

#[tokio::test(start_paused = true)]
async fn reads_a_whole_workspace() {
    let (fake, service) = connected(whole_workspace());
    let seen = Mutex::new(Vec::new());
    let inventory = connections(service)
        .inventory(&user(), &|progress| seen.lock().unwrap().push(progress))
        .await
        .unwrap();

    assert_eq!(
        inventory.workspace,
        Workspace {
            id: uuid("14beef7a-99f7-4534-a87e-70b564330a4c"),
            slug: "salarya".into(),
        }
    );
    assert_eq!(
        inventory.members,
        vec![
            Member {
                id: MemberId(uuid("50cf242c-7fa3-4cad-87d0-75b1af71c57b")),
                email: "sam.sample@example.org".into(),
            },
            Member {
                id: MemberId(uuid("50cf242c-7fa3-4cad-87d0-75b1af71c502")),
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

    let attio = record("891dcbfc-9141-415d-9b2a-2238a6cc0101");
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
                id: record("891dcbfc-9141-415d-9b2a-2238a6cc0102"),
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
                id: record("891dcbfc-9141-415d-9b2a-2238a6cc012d"),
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
                id: record("891dcbfc-9141-415d-9b2a-2238a6cc0202"),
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
                id: record("891dcbfc-9141-415d-9b2a-2238a6cc0301"),
                url: Some(
                    "https://app.attio.com/salarya/deal/891dcbfc-9141-415d-9b2a-2238a6cc0301"
                        .into(),
                ),
                name: Some("Enterprise plan".into()),
                stage: Some(StageId(uuid("11f07f01-c10f-4e05-a522-33e050bc5203"))),
                value: Some(Money {
                    amount: 99.0,
                    currency: Some("USD".into()),
                }),
                owner: Some(DealOwner::Member(MemberId(uuid(
                    "50cf242c-7fa3-4cad-87d0-75b1af71c57b",
                )))),
                company: Some(attio),
                people: vec![record("891dcbfc-9141-415d-9b2a-2238a6cc012d")],
            },
            // An API token owns it: no member to match, which the plan reports.
            Deal {
                id: record("891dcbfc-9141-415d-9b2a-2238a6cc0302"),
                url: Some(
                    "https://app.attio.com/salarya/deal/891dcbfc-9141-415d-9b2a-2238a6cc0302"
                        .into(),
                ),
                name: Some("Pilot".into()),
                stage: Some(StageId(uuid("11f07f01-c10f-4e05-a522-33e050bc5205"))),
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
                    "offset": 0,
                    "sorts": [{ "direction": "asc", "attribute": "created_at" }],
                })),
            )
        })
    );
}

#[tokio::test(start_paused = true)]
async fn an_inactive_token_must_be_reconnected() {
    let (_, service) = connected(vec![ok("self_inactive")]);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::NeedsReauth), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn without_deals_companies_and_people_still_read_and_deals_are_never_asked_for() {
    let (fake, service) = connected(
        [
            "self",
            "objects_without_deals",
            "workspace_members",
            "attributes_companies",
            "attributes_people",
            "records_companies",
            "records_people",
        ]
        .into_iter()
        .map(ok)
        .collect(),
    );
    let inventory = connections(service)
        .inventory(&user(), &|_| {})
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
        ok("self"),
        ok("objects"),
        ok("workspace_members"),
        answer(StatusCode::NOT_FOUND, fixture("not_found")),
        ok("objects"),
    ]);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::DealStagesNotFound), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn deal_stages_not_found_and_deals_gone_from_a_fresh_listing_read_as_deals_off() {
    let (fake, service) = connected(vec![
        ok("self"),
        ok("objects"),
        ok("workspace_members"),
        answer(StatusCode::NOT_FOUND, fixture("not_found")),
        ok("objects_without_deals"),
        ok("attributes_companies"),
        ok("attributes_people"),
        ok("records_companies"),
        ok("records_people"),
    ]);
    let inventory = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap();

    assert!(inventory.deals.is_empty());
    assert_eq!(inventory.warnings.len(), 1);
    assert_eq!(fake.api_calls().len(), 9);
}

#[tokio::test(start_paused = true)]
async fn records_page_by_the_documented_limit_until_a_short_page() {
    let mut responses = vec![
        ok("self"),
        ok("objects_without_deals"),
        ok("workspace_members"),
        ok("attributes_companies"),
        ok("attributes_people"),
    ];
    responses.push(company_page(1, 500));
    responses.push(company_page(1_000, 3));
    responses.push(ok("records_people"));
    let (fake, service) = connected(responses);
    let inventory = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap();

    assert_eq!(inventory.companies.len(), 503);
    let pages: Vec<_> = fake
        .api_calls()
        .iter()
        .filter(|call| call.url.ends_with("/companies/records/query"))
        .map(|call| {
            let body = call.body.clone().unwrap();
            (body["offset"].clone(), body["filter"].clone())
        })
        .collect();
    // The second page asks for records created at or after the newest read.
    assert_eq!(
        pages,
        [
            (serde_json::json!(0), serde_json::Value::Null),
            (
                serde_json::json!(0),
                serde_json::json!({ "created_at": { "$gte": "2022-11-21T13:22:49.061281000Z" } })
            ),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_page_within_one_moment_that_brings_nothing_new_fails_the_read() {
    // Every documented company is created at one moment, so after the first
    // page the read pages by offset within it; an ignored offset repeats.
    let (_, service) = connected(vec![
        ok("self"),
        ok("objects_without_deals"),
        ok("workspace_members"),
        ok("attributes_companies"),
        ok("attributes_people"),
        company_page(1, 500),
        company_page(1, 500),
        company_page(1, 500),
    ]);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::Decode(_)), "{error:?}");
}

/// A 429 as Attio sends it: `Retry-After` as an HTTP date
/// (<https://docs.attio.com/rest-api/guides/rate-limiting>), `seconds` from
/// now.
fn rate_limited(seconds: i64) -> ApiResponse {
    let mut limited = answer(StatusCode::TOO_MANY_REQUESTS, fixture("rate_limited"));
    let at = chrono::Utc::now() + chrono::Duration::seconds(seconds);
    limited.headers.insert(
        http::header::RETRY_AFTER,
        HeaderValue::from_str(&at.format("%a, %d %b %Y %H:%M:%S GMT").to_string()).unwrap(),
    );
    limited
}

/// The documented self answer with only these scopes granted.
fn self_with_scopes(scopes: &str) -> ApiResponse {
    let mut identify: serde_json::Value = serde_json::from_str(fixture("self")).unwrap();
    identify["scope"] = scopes.into();
    answer(StatusCode::OK, &identify.to_string())
}

#[tokio::test(start_paused = true)]
async fn a_rate_limit_waits_for_its_retry_after_date_and_retries() {
    let mut responses = vec![rate_limited(30)];
    responses.extend(whole_workspace());
    let (fake, service) = connected(responses);
    let started = tokio::time::Instant::now();
    let inventory = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap();

    assert_eq!(inventory.companies.len(), 2);
    assert_eq!(fake.api_calls().len(), 11);
    assert!(
        started.elapsed() >= Duration::from_secs(28),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test(start_paused = true)]
async fn a_rate_limit_that_never_lifts_is_rate_limited_and_its_last_hold_is_kept() {
    let mut responses = vec![rate_limited(1); 4];
    responses.push(rate_limited(60));
    responses.push(ok("self"));
    let (fake, service) = connected(responses);
    let attio = connections(service);
    let error = attio.inventory(&user(), &|_| {}).await.unwrap_err();

    assert!(matches!(error, AttioError::RateLimited), "{error:?}");
    assert_eq!(fake.api_calls().len(), 5);

    // The next read on this connection waits out the last answer's date.
    let started = tokio::time::Instant::now();
    let _ = attio.inventory(&user(), &|_| {}).await;
    assert!(
        started.elapsed() >= Duration::from_secs(58),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test(start_paused = true)]
async fn server_errors_that_never_stop_are_an_outage_not_a_rate_limit() {
    let failing = answer(StatusCode::SERVICE_UNAVAILABLE, "{}");
    let (_, service) = connected(vec![failing; 5]);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(
        matches!(error, AttioError::Outage { status: 503 }),
        "{error:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_refusal_with_every_scope_granted_is_forbidden_with_attios_code() {
    let (_, service) = connected(vec![
        ok("self"),
        ok("objects"),
        answer(StatusCode::FORBIDDEN, fixture("forbidden")),
    ]);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(
        matches!(
            error,
            AttioError::Forbidden {
                code: Some(AttioCode::Unauthorized)
            }
        ),
        "{error:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_refusal_for_a_scope_the_token_lacks_names_that_scope() {
    let (_, service) = connected(vec![
        self_with_scopes("object_configuration:read"),
        ok("objects"),
        answer(StatusCode::FORBIDDEN, fixture("forbidden")),
    ]);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(
        matches!(error, AttioError::MissingScope(Scope::UserManagement)),
        "{error:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_records_refusal_names_whichever_records_scope_is_missing() {
    let mut responses: Vec<ApiResponse> = [
        "objects_without_deals",
        "workspace_members",
        "attributes_companies",
        "attributes_people",
    ]
    .into_iter()
    .map(ok)
    .collect();
    responses.insert(
        0,
        self_with_scopes("object_configuration:read user_management:read"),
    );
    responses.push(answer(StatusCode::FORBIDDEN, fixture("forbidden")));
    let (_, service) = connected(responses);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(
        matches!(error, AttioError::MissingScope(Scope::RecordPermission)),
        "{error:?}"
    );
    assert_eq!(
        AttioRead::Records {
            object: Object::People,
            since: None,
            offset: 0
        }
        .scopes(),
        [Scope::RecordPermission, Scope::ObjectConfiguration]
    );
}

#[test]
fn an_error_keeps_no_provider_text_or_proxy_url() {
    const BODY_SENTINEL: &str = "sentinel-body-ada@example.org";
    const URL_SENTINEL: &str = "external_user_id=sentinel-user";
    let read = AttioRead::Objects;
    let body = serde_json::json!({
        "status_code": 400,
        "type": "invalid_request_error",
        "code": "filter_error",
        "message": BODY_SENTINEL,
    })
    .to_string();
    let errors = [
        map_error(
            read,
            TrackerError::Upstream {
                status: 400,
                message: body,
            },
            None,
        ),
        map_error(
            read,
            TrackerError::Upstream {
                status: 418,
                message: BODY_SENTINEL.into(),
            },
            None,
        ),
        map_error(
            read,
            TrackerError::Transport(rootcause::report!(
                "error sending request for url (https://api.pipedream.com/v1/connect/proxy/x?{}): {}",
                URL_SENTINEL,
                BODY_SENTINEL
            )),
            None,
        ),
        map_error(
            read,
            TrackerError::Decode(format!("expected value at line 1: {BODY_SENTINEL}")),
            None,
        ),
    ];

    for error in &errors {
        for shown in [error.to_string(), format!("{error:?}")] {
            assert!(!shown.contains("sentinel"), "{shown}");
        }
    }
    assert!(matches!(
        errors[0],
        AttioError::Upstream {
            status: 400,
            code: Some(AttioCode::FilterError)
        }
    ));
    assert!(matches!(
        errors[1],
        AttioError::Upstream {
            status: 418,
            code: None
        }
    ));
}

#[tokio::test(start_paused = true)]
async fn an_unauthorized_token_must_be_reconnected() {
    let (_, service) = connected(vec![answer(StatusCode::UNAUTHORIZED, "{}")]);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::NeedsReauth), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn a_member_without_the_required_email_fails_the_read() {
    let mut members: serde_json::Value =
        serde_json::from_str(fixture("workspace_members")).unwrap();
    members["data"][0]
        .as_object_mut()
        .unwrap()
        .remove("email_address");
    let (_, service) = connected(vec![
        ok("self"),
        ok("objects"),
        answer(StatusCode::OK, &members.to_string()),
    ]);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::Decode(_)), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn a_record_without_values_fails_the_read() {
    let mut companies: serde_json::Value =
        serde_json::from_str(fixture("records_companies")).unwrap();
    companies["data"][0]
        .as_object_mut()
        .unwrap()
        .remove("values");
    let (_, service) = connected(vec![
        ok("self"),
        ok("objects_without_deals"),
        ok("workspace_members"),
        ok("attributes_companies"),
        ok("attributes_people"),
        answer(StatusCode::OK, &companies.to_string()),
    ]);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::Decode(_)), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn an_unreadable_value_warns_by_id_and_slug_only() {
    let mut companies: serde_json::Value =
        serde_json::from_str(fixture("records_companies")).unwrap();
    companies["data"][0]["values"]["domains"][0]
        .as_object_mut()
        .unwrap()
        .remove("domain");
    let (_, service) = connected(vec![
        ok("self"),
        ok("objects_without_deals"),
        ok("workspace_members"),
        ok("attributes_companies"),
        ok("attributes_people"),
        answer(StatusCode::OK, &companies.to_string()),
        ok("records_people"),
    ]);
    let inventory = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap();

    assert_eq!(inventory.companies[0].domains, ["attio.com"]);
    assert!(
        inventory.warnings.iter().any(|warning| warning
            == "Attio company 891dcbfc-9141-415d-9b2a-2238a6cc0101: its domains value could not be read, so it is left empty."),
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

#[tokio::test]
async fn a_user_without_attio_is_not_connected() {
    let fake = FakeConnectors::new().with_catalog_app(ATTIO_APP);
    let connected = connections(Arc::new(fake.build()))
        .connected(&user())
        .await
        .unwrap();

    assert!(!connected);
}

#[test]
fn next_offset_follows_attios_pagination_guide() {
    assert_eq!(next_offset(0, 500, 500, "records").unwrap(), Some(500));
    assert_eq!(next_offset(500, 499, 500, "records").unwrap(), None);
    assert_eq!(next_offset(0, 0, 500, "records").unwrap(), None);
    assert!(next_offset(0, 501, 500, "records").is_err());
}

/// An inventory read against the stand-in, with `between` run after each
/// companies records query is answered, as an edit made in Attio mid-read.
async fn read_changing(
    standin: AttioStandin,
    between: impl Fn(&AttioStandin, usize) + Send + Sync + 'static,
) -> Inventory {
    let answered = Arc::new(Mutex::new(0_usize));
    let model = standin.clone();
    let fake = FakeConnectors::new()
        .with_catalog_app(ATTIO_APP)
        .with_connection(
            &user(),
            FakeConnection::app(ATTIO_APP).answering_with(move |call| {
                let response = model.respond(&call.method, &call.url, call.body.as_ref());
                if call.url.ends_with("/v2/objects/companies/records/query") {
                    let mut answered = answered.lock().unwrap();
                    *answered += 1;
                    between(&model, *answered);
                }
                response
            }),
        );
    connections(Arc::new(fake.build()))
        .inventory(&user(), &|_| {})
        .await
        .unwrap()
}

fn company_ids(inventory: &Inventory) -> Vec<RecordId> {
    inventory
        .companies
        .iter()
        .map(|company| company.id)
        .collect()
}

#[tokio::test]
async fn a_record_deleted_before_the_page_boundary_does_not_hide_the_next_one() {
    let standin = AttioStandin::new().with_generated_companies(501, 1);

    let inventory = read_changing(standin, |standin, answered| {
        if answered == 1 {
            standin.delete(Object::Companies, AttioStandin::generated_company(0));
        }
    })
    .await;

    let ids = company_ids(&inventory);
    assert!(ids.contains(&AttioStandin::generated_company(500)));
    assert_eq!(ids.len(), 501, "the first page's 500 and the 501st");
}

#[tokio::test]
async fn an_insert_and_a_delete_mid_read_lose_no_surviving_record() {
    let standin = AttioStandin::new().with_generated_companies(1000, 1);

    let inventory = read_changing(standin, |standin, answered| {
        if answered == 1 {
            standin.delete(Object::Companies, AttioStandin::generated_company(10));
            standin.insert_generated_company(2000, 5000);
        }
    })
    .await;

    let ids: HashSet<RecordId> = company_ids(&inventory).into_iter().collect();
    let survivors = (0..1000)
        .filter(|n| *n != 10)
        .map(AttioStandin::generated_company);
    for survivor in survivors {
        assert!(ids.contains(&survivor), "{survivor} was skipped");
    }
    assert!(ids.contains(&AttioStandin::generated_company(2000)));
}

#[tokio::test]
async fn records_created_at_one_moment_beyond_a_page_are_all_read() {
    let standin = AttioStandin::new().with_generated_companies(1200, 0);

    let inventory = read_changing(standin, |_, _| {}).await;

    let ids: HashSet<RecordId> = company_ids(&inventory).into_iter().collect();
    assert_eq!(ids.len(), 1200);
    assert_eq!(inventory.companies.len(), 1200);
}

/// A full attributes page of `count` copies of the first documented company
/// attribute, each with its own id and slug.
fn attribute_page(count: u32) -> ApiResponse {
    let template: serde_json::Value =
        serde_json::from_str(fixture("attributes_companies")).unwrap();
    let attribute = template["data"][0].clone();
    let data: Vec<serde_json::Value> = (0..u128::from(count))
        .map(|n| {
            let mut attribute = attribute.clone();
            attribute["id"]["attribute_id"] = Uuid::from_u128(0xa77 + n).to_string().into();
            attribute["api_slug"] = format!("custom_{n}").into();
            attribute["is_system_attribute"] = false.into();
            attribute
        })
        .collect();
    answer(
        StatusCode::OK,
        &serde_json::json!({ "data": data }).to_string(),
    )
}

#[tokio::test(start_paused = true)]
async fn an_attributes_page_repeated_by_an_ignored_offset_fails_the_read() {
    let (_, service) = connected(vec![
        ok("self"),
        ok("objects_without_deals"),
        ok("workspace_members"),
        attribute_page(100),
        attribute_page(100),
        attribute_page(0),
        ok("attributes_people"),
        ok("records_companies"),
        ok("records_people"),
    ]);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::Decode(_)), "{error:?}");
}

/// Read the documented workspace without deals, with its companies answer
/// changed by `edit`.
async fn read_companies(
    edit: impl FnOnce(&mut serde_json::Value),
) -> Result<Inventory, AttioError> {
    let mut companies: serde_json::Value =
        serde_json::from_str(fixture("records_companies")).unwrap();
    edit(&mut companies);
    let (_, service) = connected(vec![
        ok("self"),
        ok("objects_without_deals"),
        ok("workspace_members"),
        ok("attributes_companies"),
        ok("attributes_people"),
        answer(StatusCode::OK, &companies.to_string()),
        ok("records_people"),
    ]);
    connections(service).inventory(&user(), &|_| {}).await
}

const NAME_LEFT_EMPTY: &str = "Attio company 891dcbfc-9141-415d-9b2a-2238a6cc0101: its name value could not be read, so it is left empty.";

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
    let mut objects: serde_json::Value = serde_json::from_str(fixture("objects")).unwrap();
    objects["data"][0]
        .as_object_mut()
        .unwrap()
        .remove("api_slug");
    let mut responses = whole_workspace();
    responses[1] = answer(StatusCode::OK, &objects.to_string());
    let (_, service) = connected(responses);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::Decode(_)), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn a_deal_owned_by_an_api_token_has_an_owner_who_is_not_a_member() {
    let mut deals: serde_json::Value = serde_json::from_str(fixture("records_deals")).unwrap();
    deals["data"][0]["values"]["owner"][0]["referenced_actor_type"] = "api-token".into();
    let mut responses = whole_workspace();
    responses[9] = answer(StatusCode::OK, &deals.to_string());
    let (_, service) = connected(responses);
    let inventory = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap();

    assert_eq!(inventory.deals[0].owner, Some(DealOwner::NotAMember));
}

/// Read the stand-in while `change` alters the user's Attio connection once
/// the last records query (deals) has been answered.
async fn read_while_connection_changes(
    change: impl Fn(&connectors::fake::FakeAccounts) + Send + Sync + 'static,
) -> Result<Inventory, AttioError> {
    let standin = AttioStandin::new();
    let fake = FakeConnectors::new().with_catalog_app(ATTIO_APP);
    let accounts = fake.accounts();
    let fake = fake.with_connection(
        &user(),
        FakeConnection::app(ATTIO_APP)
            .with_account("first")
            .answering_with(move |call| {
                let response = standin.respond(&call.method, &call.url, call.body.as_ref());
                if call.url.ends_with("/v2/objects/deals/records/query") {
                    change(&accounts);
                }
                response
            }),
    );
    connections(Arc::new(fake.build()))
        .inventory(&user(), &|_| {})
        .await
}

#[tokio::test]
async fn a_connection_turned_off_during_the_read_returns_no_inventory() {
    let error = read_while_connection_changes(|accounts| accounts.disable(&user(), ATTIO_APP))
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::NotConnected), "{error:?}");
}

#[tokio::test]
async fn a_connection_switched_to_another_account_during_the_read_returns_no_inventory() {
    let error = read_while_connection_changes(|accounts| {
        accounts.switch(&user(), ATTIO_APP, "second");
    })
    .await
    .unwrap_err();

    assert!(matches!(error, AttioError::ConnectionChanged), "{error:?}");
}

#[tokio::test]
async fn an_unchanged_connection_keeps_its_inventory() {
    let inventory = read_while_connection_changes(|_| {}).await.unwrap();

    assert_eq!(inventory.companies.len(), 5);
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
