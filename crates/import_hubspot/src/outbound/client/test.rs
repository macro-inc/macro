use super::*;
use crate::domain::{Activity, ActivityBody, ActivityDetail};
use connectors::fake::{FakeConnection, FakeConnectors};
use connectors::{ApiResponse, Connectors};
use http::{HeaderMap, StatusCode};
use std::sync::Mutex;
use strum::IntoEnumIterator;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@example.com").unwrap()
}

fn fixture(name: &str) -> ApiResponse {
    let body = match name {
        "account" => include_str!("fixtures/account.json"),
        "owners_page1" => include_str!("fixtures/owners_page1.json"),
        "owners_page2" => include_str!("fixtures/owners_page2.json"),
        "owners_archived" => include_str!("fixtures/owners_archived.json"),
        "pipelines" => include_str!("fixtures/pipelines.json"),
        "companies_page1" => include_str!("fixtures/companies_page1.json"),
        "companies_page2" => include_str!("fixtures/companies_page2.json"),
        "contacts_page1" => include_str!("fixtures/contacts_page1.json"),
        "contact_7001_companies_v4" => include_str!("fixtures/contact_7001_companies_v4.json"),
        "deals_page1" => include_str!("fixtures/deals_page1.json"),
        "properties_companies" => include_str!("fixtures/properties_companies.json"),
        "properties_contacts" => include_str!("fixtures/properties_contacts.json"),
        "properties_deals" => include_str!("fixtures/properties_deals.json"),
        "emails_page1" => include_str!("fixtures/emails_page1.json"),
        "notes_page1" => include_str!("fixtures/notes_page1.json"),
        "note_9101_contacts_v4" => include_str!("fixtures/note_9101_contacts_v4.json"),
        "meetings_page1" => include_str!("fixtures/meetings_page1.json"),
        "meetings_page2" => include_str!("fixtures/meetings_page2.json"),
        other => panic!("no fixture {other}"),
    };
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
        .with_catalog_app(HUBSPOT_APP)
        .with_connection(
            &user(),
            FakeConnection::app(HUBSPOT_APP).answering_in_turn(responses),
        );
    let service = Arc::new(fake.build());
    (fake, service)
}

fn connections(service: Arc<Connectors>) -> HubspotApi<Connectors> {
    HubspotApi::with_interval(service, Duration::ZERO)
}

/// Every fixture, in the order a full read asks for them.
fn full_portal() -> Vec<ApiResponse> {
    [
        "account",
        "owners_page1",
        "owners_page2",
        "owners_archived",
        "pipelines",
        "companies_page1",
        "companies_page2",
        "contacts_page1",
        "contact_7001_companies_v4",
        "deals_page1",
        "properties_companies",
        "properties_contacts",
        "properties_deals",
    ]
    .into_iter()
    .map(fixture)
    .collect()
}

fn id(value: &str) -> RecordId {
    RecordId::try_from(value.to_owned()).unwrap()
}

fn key(value: &str) -> PipelineKey {
    PipelineKey::try_from(value.to_owned()).unwrap()
}

#[test]
fn every_read_is_a_fixed_get_or_batch_read_on_the_crm_api() {
    let reads = [
        HubspotRead::AccountDetails,
        HubspotRead::Owners { archived: false },
        HubspotRead::Owners { archived: true },
        HubspotRead::DealPipelines,
    ]
    .into_iter()
    .chain(ObjectType::iter().map(HubspotRead::Objects))
    .chain(ObjectType::iter().map(HubspotRead::Properties))
    .chain(
        ObjectType::iter()
            .filter(|o| *o != ObjectType::Company)
            .map(|from| HubspotRead::CompanyLinks { from, id: id("42") }),
    )
    .chain(ActivityType::iter().map(HubspotRead::Activities))
    .chain(ActivityType::iter().flat_map(|from| {
        ObjectType::iter().map(move |to| HubspotRead::ActivityLinks {
            from,
            id: id("42"),
            to,
        })
    }));
    for read in reads {
        let url = read.url(Some("a&b=c")).unwrap();
        assert!(url.starts_with("https://api.hubapi.com/"), "{url}");
        assert!(!url.contains("b=c"), "cursor must be encoded: {url}");
        assert_eq!(read.method(), Method::GET);
    }
}

#[tokio::test(start_paused = true)]
async fn reads_a_whole_portal() {
    let (fake, service) = connected(full_portal());
    let seen = Mutex::new(Vec::new());
    let inventory = connections(service)
        .inventory(&user(), &|progress| seen.lock().unwrap().push(progress))
        .await
        .unwrap();

    assert_eq!(
        inventory.portal,
        Portal {
            id: 248109388,
            currency: Some("USD".into()),
            ui_domain: Some("app.hubspot.com".into()),
        }
    );
    assert_eq!(
        inventory.owners,
        vec![
            Owner {
                id: id("101"),
                email: Some("ada@example.com".into()),
                archived: false
            },
            Owner {
                id: id("102"),
                email: Some("nomacro@example.org".into()),
                archived: false
            },
            Owner {
                id: id("103"),
                email: Some("gone@example.com".into()),
                archived: true
            },
        ]
    );

    // Pipelines and stages in display order; archived ones left out.
    assert_eq!(
        inventory
            .pipelines
            .iter()
            .map(|p| (
                p.label.as_str(),
                p.stages
                    .iter()
                    .map(|s| s.label.as_str())
                    .collect::<Vec<_>>()
            ))
            .collect::<Vec<_>>(),
        vec![
            (
                "Sales Pipeline",
                vec!["Appointment scheduled", "Closed won", "Closed lost"]
            ),
            ("Partners", vec!["Intro", "Signed"]),
        ]
    );
    let won = &inventory.pipelines[0].stages[1];
    assert_eq!(
        won,
        &Stage {
            id: key("closedwon"),
            label: "Closed won".into(),
            closed: true,
            probability: Some(1.0),
        }
    );

    assert_eq!(
        inventory.companies,
        vec![
            Company {
                id: id("5001"),
                name: Some("Acme".into()),
                domain: Some("acme.example".into()),
                website: Some("https://acme.example".into()),
                additional_domains: vec!["acme-io.example".into(), "acme-labs.example".into()],
                owner: Some(id("101")),
            },
            Company {
                id: id("5002"),
                name: None,
                domain: None,
                website: Some("http://www.globex.example/about".into()),
                additional_domains: vec![],
                owner: None,
            },
            Company {
                id: id("5003"),
                name: Some("Gmail person".into()),
                domain: Some("gmail.com".into()),
                website: None,
                additional_domains: vec![],
                owner: None,
            },
        ]
    );

    assert_eq!(
        inventory.contacts,
        vec![
            Contact {
                id: id("7001"),
                first_name: Some("Grace".into()),
                last_name: Some("Hopper".into()),
                email: Some("grace@acme.example".into()),
                additional_emails: vec![
                    "g.hopper@acme-io.example".into(),
                    "grace.home@example.net".into()
                ],
                companies: vec![
                    CompanyLink {
                        company: id("5001"),
                        primary: true
                    },
                    CompanyLink {
                        company: id("5002"),
                        primary: false
                    },
                    CompanyLink {
                        company: id("5003"),
                        primary: false
                    },
                ],
                owner: Some(id("102")),
            },
            Contact {
                id: id("7002"),
                first_name: None,
                last_name: None,
                email: None,
                additional_emails: vec![],
                companies: vec![],
                owner: None,
            },
        ]
    );

    assert_eq!(
        inventory.deals,
        vec![
            Deal {
                id: id("9001"),
                name: Some("Acme renewal".into()),
                pipeline: Some(key("default")),
                stage: Some(key("closedwon")),
                amount: Some(12500.5),
                currency: Some("EUR".into()),
                close_date: Some("2026-03-01T00:00:00Z".into()),
                companies: vec![
                    CompanyLink {
                        company: id("5002"),
                        primary: false
                    },
                    CompanyLink {
                        company: id("5001"),
                        primary: true
                    },
                ],
                owner: Some(id("101")),
            },
            Deal {
                id: id("9002"),
                name: Some("Orphan".into()),
                pipeline: Some(key("75e28846-ad0d-4be2-a027-5e1da6590b98")),
                stage: Some(key("1001")),
                amount: None,
                currency: None,
                close_date: None,
                companies: vec![],
                owner: Some(id("103")),
            },
        ]
    );

    assert_eq!(
        inventory.custom_properties,
        vec![
            CustomProperties {
                object: ObjectType::Company,
                names: vec!["arr_band".into(), "tier".into()],
            },
            CustomProperties {
                object: ObjectType::Deal,
                names: vec!["renewal_date".into()],
            },
        ]
    );

    // The unreadable company and the unparseable amount are reported, not dropped silently.
    assert_eq!(inventory.warnings.len(), 2, "{:?}", inventory.warnings);
    assert!(inventory.warnings.iter().all(|w| !w.contains("Broken")));

    assert_eq!(
        seen.lock().unwrap().last(),
        Some(&ReadProgress {
            companies: 3,
            contacts: 2,
            deals: 2,
            activities: 0,
        })
    );

    let urls: Vec<String> = fake.api_calls().into_iter().map(|c| c.url).collect();
    assert_eq!(urls.len(), 13);
    assert!(urls[2].contains("after=101"), "{}", urls[2]);
    assert!(urls[3].contains("archived=true"), "{}", urls[3]);
    assert!(urls[5].contains("properties=name"), "{}", urls[5]);
    assert!(urls[7].contains("associations=companies"), "{}", urls[7]);
    assert!(
        urls[8].starts_with(
            "https://api.hubapi.com/crm/v4/objects/contacts/7001/associations/companies"
        ) && !urls[8].contains("after="),
        "{}",
        urls[8]
    );
    assert!(fake.api_calls().iter().all(|c| c.method == Method::GET));
}

#[tokio::test(start_paused = true)]
async fn a_repeated_cursor_fails_instead_of_truncating() {
    let page = r#"{"results": [], "paging": {"next": {"after": "same"}}}"#;
    let (_, service) = connected(vec![
        fixture("account"),
        answer(StatusCode::OK, page),
        answer(StatusCode::OK, page),
    ]);
    let result = connections(service).inventory(&user(), &|_| {}).await;
    assert!(matches!(result, Err(HubspotError::Decode(_))), "{result:?}");
}

#[tokio::test(start_paused = true)]
async fn a_denied_required_read_names_its_scope() {
    let mut responses = full_portal();
    responses.truncate(10);
    responses[9] = answer(
        StatusCode::FORBIDDEN,
        r#"{"status":"error","category":"MISSING_SCOPES","message":"This app hasn't been granted all required scopes"}"#,
    );
    let (_, service) = connected(responses);
    let result = connections(service).inventory(&user(), &|_| {}).await;
    assert!(
        matches!(result, Err(HubspotError::MissingScope(Scope::Deals))),
        "{result:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_refusal_without_missing_scopes_is_not_called_a_scope() {
    let mut responses = full_portal();
    responses.truncate(10);
    responses[9] = answer(
        StatusCode::FORBIDDEN,
        r#"{"status":"error","category":"FORBIDDEN","message":"Portal locked"}"#,
    );
    let (_, service) = connected(responses);
    let result = connections(service).inventory(&user(), &|_| {}).await;
    assert!(
        matches!(result, Err(HubspotError::Upstream { status: 403, .. })),
        "{result:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn denied_property_schemas_only_warn() {
    let mut responses = full_portal();
    for response in &mut responses[10..] {
        *response = answer(StatusCode::FORBIDDEN, "{}");
    }
    let (_, service) = connected(responses);
    let inventory = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap();
    assert!(inventory.custom_properties.is_empty());
    assert_eq!(
        inventory
            .warnings
            .iter()
            .filter(|w| w.contains("property definitions"))
            .count(),
        3,
        "{:?}",
        inventory.warnings
    );
}

#[tokio::test(start_paused = true)]
async fn an_unauthorized_grant_is_not_connected() {
    let (_, service) = connected(vec![answer(StatusCode::UNAUTHORIZED, "{}")]);
    let result = connections(service).inventory(&user(), &|_| {}).await;
    assert!(
        matches!(result, Err(HubspotError::NotConnected)),
        "{result:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn persistent_rate_limits_are_unavailable() {
    let (fake, service) = connected(
        (0..5)
            .map(|_| {
                answer(
                    StatusCode::TOO_MANY_REQUESTS,
                    r#"{"category":"RATE_LIMITS"}"#,
                )
            })
            .collect(),
    );
    let result = connections(service).inventory(&user(), &|_| {}).await;
    assert!(
        matches!(result, Err(HubspotError::Unavailable)),
        "{result:?}"
    );
    assert_eq!(fake.api_calls().len(), 5);
}

#[tokio::test(start_paused = true)]
async fn no_connection_is_not_connected() {
    let fake = FakeConnectors::new().with_catalog_app(HUBSPOT_APP);
    let service = Arc::new(fake.build());
    let result = connections(service).inventory(&user(), &|_| {}).await;
    assert!(
        matches!(result, Err(HubspotError::NotConnected)),
        "{result:?}"
    );
}

#[test]
fn bodies_never_reach_errors() {
    // The transport keeps no provider text, so the error carries Macro's.
    let error = map_error(
        HubspotRead::Objects(ObjectType::Contact),
        TrackerError::Upstream {
            status: 400,
            reason: import_tracker::domain::model::UpstreamReason::Other,
        },
    );
    match error {
        HubspotError::Upstream { status, message } => {
            assert_eq!(status, 400);
            assert_eq!(message, "HubSpot rejected this read.");
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn whether_hubspot_is_connected_is_known_without_reading_it() {
    let fake = FakeConnectors::new().with_catalog_app(HUBSPOT_APP);
    let unconnected = connections(Arc::new(fake.build()));
    assert!(!unconnected.connected(&user()).await.unwrap());

    let (_, service) = connected(Vec::new());
    assert!(connections(service).connected(&user()).await.unwrap());
}

#[tokio::test(start_paused = true)]
async fn a_page_without_results_fails_instead_of_reading_as_empty() {
    let (_, service) = connected(vec![fixture("account"), answer(StatusCode::OK, "{}")]);
    let result = connections(service).inventory(&user(), &|_| {}).await;
    assert!(matches!(result, Err(HubspotError::Decode(_))), "{result:?}");
}

/// A full portal's fixtures, then every activity fixture, in the order a
/// read with activities asks for them.
fn logged_activities() -> Vec<ApiResponse> {
    full_portal()
        .into_iter()
        .chain(
            [
                "emails_page1",
                "notes_page1",
                "note_9101_contacts_v4",
                "meetings_page1",
                "meetings_page2",
            ]
            .into_iter()
            .map(fixture),
        )
        .collect()
}

#[tokio::test(start_paused = true)]
async fn reads_logged_emails_notes_and_meetings_with_what_they_are_filed_under() {
    let (fake, service) = connected(logged_activities());
    let seen = Mutex::new(Vec::new());
    let (inventory, activities) = connections(service)
        .inventory_with_activities(&user(), &|progress| seen.lock().unwrap().push(progress))
        .await
        .unwrap();

    assert_eq!(
        activities,
        vec![
            Activity {
                id: id("9001"),
                detail: ActivityDetail::Email {
                    subject: Some("Renewal terms".into()),
                    direction: Some("EMAIL".into()),
                    from: Some("ada@example.com".into()),
                    to: vec!["grace@acme.example".into(), "legal@acme.example".into()],
                },
                // An email's plain text is kept over its HTML.
                body: Some(ActivityBody::Text("Hi Grace,\n\nTerms attached.".into())),
                occurred: Some("2026-03-04T15:00:00.000Z".into()),
                logged: Some("2026-03-04T15:02:11.000Z".into()),
                owner: Some(id("101")),
                attachments: 0,
                contacts: vec![id("7001")],
                // Two association labels to one company are one link.
                companies: vec![id("5001")],
                deals: vec![id("8001")],
            },
            // No body, two attachments, filed under nothing.
            Activity {
                id: id("9002"),
                detail: ActivityDetail::Email {
                    subject: Some("Re: Renewal terms".into()),
                    direction: Some("INCOMING_EMAIL".into()),
                    from: None,
                    to: vec![],
                },
                body: None,
                occurred: Some("2026-03-05T09:30:00.000Z".into()),
                logged: None,
                owner: None,
                attachments: 2,
                contacts: vec![],
                companies: vec![],
                deals: vec![],
            },
            Activity {
                id: id("9101"),
                detail: ActivityDetail::Note,
                body: Some(ActivityBody::Html(
                    "<p>Wants <strong>annual</strong> billing.</p>".into()
                )),
                occurred: Some("2026-02-01T10:00:00.000Z".into()),
                logged: Some("2026-02-01T10:00:05.000Z".into()),
                owner: Some(id("102")),
                attachments: 0,
                // The inline page was not the last: the rest is read from v4.
                contacts: vec![id("7001"), id("7002")],
                companies: vec![],
                deals: vec![id("8001")],
            },
            Activity {
                id: id("9201"),
                detail: ActivityDetail::Meeting {
                    title: Some("Kickoff".into()),
                    internal_notes: Some("<p>Budget holder was absent.</p>".into()),
                    start: Some("2026-04-10T14:00:00.000Z".into()),
                    end: Some("2026-04-10T14:45:00.000Z".into()),
                    location: Some("Video call".into()),
                    outcome: Some("COMPLETED".into()),
                },
                body: Some(ActivityBody::Html("<p>Agenda: scope and dates.</p>".into())),
                occurred: Some("2026-04-10T14:00:00.000Z".into()),
                logged: Some("2026-04-08T08:00:00.000Z".into()),
                owner: Some(id("101")),
                attachments: 0,
                contacts: vec![id("7001")],
                companies: vec![],
                deals: vec![id("8001")],
            },
            Activity {
                id: id("9202"),
                detail: ActivityDetail::Meeting {
                    title: Some("Follow-up".into()),
                    internal_notes: None,
                    start: None,
                    end: None,
                    location: None,
                    outcome: None,
                },
                body: None,
                occurred: Some("2026-04-12T09:00:00.000Z".into()),
                logged: None,
                owner: None,
                attachments: 0,
                contacts: vec![],
                companies: vec![],
                deals: vec![],
            },
        ]
    );
    // The email with a malformed id is reported by type only.
    assert_eq!(
        inventory.warnings.last().map(String::as_str),
        Some("Skipped a HubSpot email with a malformed id.")
    );
    assert_eq!(seen.lock().unwrap().last().unwrap().activities, 5);

    let urls: Vec<String> = fake.api_calls().into_iter().map(|c| c.url).collect();
    // Activities are read after the records, through the same connection.
    let urls = &urls[full_portal().len()..];
    assert_eq!(urls.len(), 5, "{urls:?}");
    assert!(
        urls[0].starts_with("https://api.hubapi.com/crm/v3/objects/emails?limit=100")
            && urls[0].contains("hs_email_text")
            && urls[0].contains("associations=contacts%2Ccompanies%2Cdeals"),
        "{}",
        urls[0]
    );
    assert!(
        urls[1].starts_with("https://api.hubapi.com/crm/v3/objects/notes?"),
        "{}",
        urls[1]
    );
    assert!(
        urls[2]
            .starts_with("https://api.hubapi.com/crm/v4/objects/notes/9101/associations/contacts")
            && !urls[2].contains("after="),
        "{}",
        urls[2]
    );
    assert!(
        urls[4].starts_with("https://api.hubapi.com/crm/v3/objects/meetings?")
            && urls[4].contains("after=9201"),
        "{}",
        urls[4]
    );
    assert!(fake.api_calls().iter().all(|c| c.method == Method::GET));
}

#[tokio::test(start_paused = true)]
async fn an_activity_type_the_grant_may_not_read_is_left_out_with_a_warning() {
    let mut responses = full_portal();
    responses.extend([
        answer(
            StatusCode::FORBIDDEN,
            r#"{"category":"MISSING_SCOPES","message":"needs sales-email-read"}"#,
        ),
        fixture("notes_page1"),
        fixture("note_9101_contacts_v4"),
        fixture("meetings_page2"),
    ]);
    let (inventory, activities) = connections(connected(responses).1)
        .inventory_with_activities(&user(), &|_| {})
        .await
        .unwrap();

    assert_eq!(
        activities
            .iter()
            .map(|activity| activity.id.as_str())
            .collect::<Vec<_>>(),
        ["9101", "9202"]
    );
    // HubSpot's text is not kept.
    assert_eq!(
        inventory.warnings.last().map(String::as_str),
        Some("HubSpot did not allow reading emails, so they stay in HubSpot.")
    );
}

#[test]
fn text_drops_nul_which_postgres_cannot_store() {
    assert_eq!(text(Some(" a\0b \0".into())), Some("ab".into()));
}
