//! Making a company or person private, or Team again, over the CRM routes with
//! the real access checks and storage: who may, who then sees the record and
//! is told, and that a program or a service acting with a person's access may
//! not.

use std::sync::{Arc, Mutex};

use axum::{
    Router,
    body::{Body, to_bytes},
    extract::Request,
    http::StatusCode,
};
use crm_core::{
    model::CrmError,
    record_changes::{ChangedRecord, RecordChanges, RecordViewers},
    record_visibility::PrivateRecordsGate,
    service::CrmServiceImpl,
    stages::NoOpCrmStageService,
};
use crm_inbound::axum_router::{CrmRouterState, crm_router};
use crm_outbound::{
    companies_repo::CompaniesRepositoryImpl, no_op_resolver::NoOpCompanyMetadataResolver,
};
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;
use {
    macro_authorization_core::models::CredentialOrigin,
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::models::MacroAuthorizationError,
    macro_authorization_core::models::ValidatedCredential,
    macro_authorization_core::models::ValidatedIdentity,
    macro_authorization_core::ports::JwtValidator,
    macro_authorization_core::ports::NoBotAuthorizer,
    macro_authorization_core::ports::NoUserApiKeyAuthorizer,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::{CODE_EXECUTION_HEADER, MacroAuthorizationState},
};

const TEAM: Uuid = Uuid::from_u128(0xb0);
const ADDED_COMPANY: Uuid = Uuid::from_u128(0xbc1);
const OWN_PRIVATE_COMPANY: Uuid = Uuid::from_u128(0xbc2);
const FLAG_OFF_PRIVATE_COMPANY: Uuid = Uuid::from_u128(0xbc3);
const PERSON_AT_ADDED_COMPANY: Uuid = Uuid::from_u128(0xb11);
const PERSON_TO_MOVE: Uuid = Uuid::from_u128(0xb12);
const PERSON_WHO_STAYS: Uuid = Uuid::from_u128(0xb13);

const INTERNAL_KEY: &str = "fixture-only";

/// Who sends a request, with whose access.
#[derive(Clone, Copy)]
enum Sender<'a> {
    /// The fixture member in the app.
    Person(&'a str),
    /// A code-mode program holding the member's own credential.
    CodeMode(&'a str),
    /// The member's credential signed for one of their agents.
    Agent(&'a str),
    /// A Macro API token for the member, as a script with the SDK holds.
    Sdk(&'a str),
    /// An internal service acting for the member.
    Internal(&'a str),
}

/// Signs in as the fixture member its bearer token names, for one of their
/// agents when it ends in `+agent`, or with a Macro API token when it ends in
/// `+sdk`.
#[derive(Clone)]
struct FixtureCredential;

impl JwtValidator for FixtureCredential {
    fn validate_credential(
        &self,
        token: &str,
    ) -> Result<ValidatedCredential, rootcause::Report<MacroAuthorizationError>> {
        let (member, agent_id, origin) = if let Some(member) = token.strip_suffix("+agent") {
            (
                member,
                Some(bot_id::MACRO_NEW_BOT_ID),
                CredentialOrigin::Session,
            )
        } else if let Some(member) = token.strip_suffix("+sdk") {
            (member, None, CredentialOrigin::MacroApiJwt)
        } else {
            (token, None, CredentialOrigin::Session)
        };
        let user = match member {
            "record-owner" | "teammate" | "flag-off" => format!("macro|{member}@example.com"),
            _ => {
                return Err(rootcause::Report::new(
                    MacroAuthorizationError::InvalidCredentials,
                ));
            }
        };
        Ok(ValidatedCredential {
            origin,
            identity: ValidatedIdentity {
                agent_id,
                agent_via: None,
                routine_id: None,
                artifact_id: None,
                user_id: user,
                fusion_user_id: "fixture".into(),
                organization_id: None,
                permissions: None,
            },
        })
    }
}

/// Private records are on for everyone but the `flag-off` member.
#[derive(Debug)]
struct OnExceptFlagOff;

#[async_trait::async_trait]
impl PrivateRecordsGate for OnExceptFlagOff {
    async fn enabled_for(&self, actor: MacroUserIdStr<'_>) -> Result<bool, CrmError> {
        Ok(actor.as_ref() != "macro|flag-off@example.com")
    }
}

/// A flag check that fails for everyone, as a PostHog timeout does.
#[derive(Debug)]
struct Unread;

#[async_trait::async_trait]
impl PrivateRecordsGate for Unread {
    async fn enabled_for(&self, _: MacroUserIdStr<'_>) -> Result<bool, CrmError> {
        Err(CrmError::PrivateRecordsAvailabilityUnknown)
    }
}

/// What the service told about record changes, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Told {
    ReadViewers(Vec<ChangedRecord>),
    VisibilityChanged(Vec<ChangedRecord>),
}

#[derive(Debug, Default, Clone)]
struct RecordedChanges(Arc<Mutex<Vec<Told>>>);

impl RecordedChanges {
    fn take(&self) -> Vec<Told> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

#[async_trait::async_trait]
impl RecordChanges for RecordedChanges {
    fn record_changed(&self, _: ChangedRecord) {}

    async fn viewers(&self, records: &[ChangedRecord]) -> Vec<RecordViewers> {
        self.0
            .lock()
            .unwrap()
            .push(Told::ReadViewers(records.to_vec()));
        Vec::new()
    }

    fn visibility_changed(&self, records: Vec<ChangedRecord>, _: Vec<RecordViewers>) {
        self.0
            .lock()
            .unwrap()
            .push(Told::VisibilityChanged(records));
    }

    fn company_visibility_changed(
        &self,
        company: uuid::Uuid,
        people: Vec<uuid::Uuid>,
        _: Vec<MacroUserIdStr<'static>>,
    ) {
        self.0.lock().unwrap().push(Told::VisibilityChanged(
            std::iter::once(ChangedRecord::Company(company))
                .chain(people.into_iter().map(ChangedRecord::Contact))
                .collect(),
        ));
    }
}

fn app(pool: &PgPool) -> Router {
    app_telling(pool, RecordedChanges::default())
}

fn app_telling(pool: &PgPool, changes: RecordedChanges) -> Router {
    gated_app(pool, Arc::new(OnExceptFlagOff), changes)
}

fn gated_app(pool: &PgPool, gate: Arc<dyn PrivateRecordsGate>, changes: RecordedChanges) -> Router {
    let service = CrmServiceImpl::new(
        CompaniesRepositoryImpl::new(pool.clone()),
        NoOpCompanyMetadataResolver,
    )
    .with_private_records_gate(gate)
    .with_record_changes(Arc::new(changes));
    crm_router(CrmRouterState {
        service: Arc::new(service),
        stage_service: Arc::new(NoOpCrmStageService),
        entity_access_service: Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
            pool.clone(),
        ))),
        authorization_state: MacroAuthorizationState::new(Arc::new(
            MacroAuthorizationServiceImpl::new(
                FixtureCredential,
                InternalAuthConfig {
                    api_key: INTERNAL_KEY.into(),
                    default_user_id: None,
                },
                NoBotAuthorizer,
                NoUserApiKeyAuthorizer,
            ),
        )),
    })
}

/// `program`: a code-mode program sends it with the member's credential.
async fn send(
    app: &Router,
    user: &str,
    method: &str,
    uri: &str,
    body: Option<Value>,
    program: bool,
) -> (StatusCode, Value) {
    let sender = if program {
        Sender::CodeMode(user)
    } else {
        Sender::Person(user)
    };
    send_as(app, sender, method, uri, body).await
}

async fn send_as(
    app: &Router,
    sender: Sender<'_>,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let builder = Request::builder().method(method).uri(uri);
    let builder = match sender {
        Sender::Person(user) => builder.header("authorization", format!("Bearer {user}")),
        Sender::CodeMode(user) => builder
            .header("authorization", format!("Bearer {user}"))
            .header(CODE_EXECUTION_HEADER, "1"),
        Sender::Agent(user) => builder.header("authorization", format!("Bearer {user}+agent")),
        Sender::Sdk(user) => builder.header("authorization", format!("Bearer {user}+sdk")),
        Sender::Internal(user) => builder.header("x-internal-auth-key", INTERNAL_KEY).header(
            "x-internal-macro-user-id",
            format!("macro|{user}@example.com"),
        ),
    };
    let request = match body {
        Some(body) => builder
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())),
        None => builder.body(Body::empty()),
    }
    .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn visibility(app: &Router, user: &str, record: &str, id: Uuid) -> (StatusCode, Value) {
    send(
        app,
        user,
        "GET",
        &format!("/{record}/{id}/visibility"),
        None,
        false,
    )
    .await
}

async fn set_visibility(
    app: &Router,
    user: &str,
    record: &str,
    id: Uuid,
    to: &str,
    program: bool,
) -> (StatusCode, Value) {
    send(
        app,
        user,
        "PUT",
        &format!("/{record}/{id}/visibility"),
        Some(json!({ "visibility": to })),
        program,
    )
    .await
}

/// A record the caller can't see answers its visibility, and a change to it,
/// as its own read does.
async fn hidden_from(app: &Router, user: &str, record: &str, id: Uuid) {
    let (read, _) = send(app, user, "GET", &format!("/{record}/{id}"), None, false).await;
    assert_ne!(read, StatusCode::OK, "{user} reads {record}/{id}");
    assert_eq!(visibility(app, user, record, id).await.0, read);
    for to in ["team", "private"] {
        assert_eq!(
            set_visibility(app, user, record, id, to, false).await.0,
            read,
            "{user} sets {record}/{id} to {to}"
        );
    }
}

async fn stored(pool: &PgPool, table: &str, id: Uuid) -> (String, Option<String>) {
    sqlx::query_as(&format!(
        "SELECT visibility, user_id FROM {table} WHERE id = $1"
    ))
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn member_revision(app: &Router, user: &str) -> Value {
    let (status, body) = send(app, user, "GET", "/member-access", None, false).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["visibility_revision"].clone()
}

async fn revision(pool: &PgPool) -> i64 {
    sqlx::query_scalar(
        "SELECT COALESCE((SELECT visibility_revision FROM team_crm_settings WHERE team_id = $1), 0)",
    )
    .bind(TEAM)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/record_visibility.sql")
)]
async fn whoever_added_a_company_makes_it_private_and_shares_it_again(pool: PgPool) {
    let app = app(&pool);
    let team = json!({"visibility": "team", "eligibility": "eligible", "authoring": true});
    assert_eq!(
        visibility(&app, "record-owner", "companies", ADDED_COMPANY).await,
        (StatusCode::OK, team.clone())
    );
    assert_eq!(
        visibility(&app, "flag-off", "companies", ADDED_COMPANY).await,
        (
            StatusCode::OK,
            json!({"visibility": "team", "eligibility": null, "authoring": false})
        )
    );

    let (status, body) = set_visibility(
        &app,
        "flag-off",
        "companies",
        ADDED_COMPANY,
        "private",
        false,
    )
    .await;
    assert_eq!(
        (status, &body["code"]),
        (StatusCode::FORBIDDEN, &json!("private_records_unavailable")),
        "{body}"
    );
    let (status, body) = set_visibility(
        &app,
        "teammate",
        "companies",
        ADDED_COMPANY,
        "private",
        false,
    )
    .await;
    assert_eq!(
        (status, &body["code"]),
        (StatusCode::CONFLICT, &json!("no_ownership_evidence")),
        "{body}"
    );
    let (status, body) = set_visibility(
        &app,
        "record-owner",
        "companies",
        ADDED_COMPANY,
        "private",
        true,
    )
    .await;
    assert_eq!(
        (status, &body["code"]),
        (StatusCode::FORBIDDEN, &json!("private_records_unavailable")),
        "a code-mode program with the person's credential: {body}"
    );
    assert_eq!(
        stored(&pool, "crm_companies", ADDED_COMPANY).await,
        ("team".into(), None)
    );
    assert_eq!(revision(&pool).await, 0);

    assert_eq!(
        set_visibility(
            &app,
            "record-owner",
            "companies",
            ADDED_COMPANY,
            "private",
            false
        )
        .await,
        (
            StatusCode::OK,
            json!({"visibility": "private", "eligibility": "eligible", "authoring": true})
        )
    );
    assert_eq!(
        stored(&pool, "crm_companies", ADDED_COMPANY).await,
        (
            "private".into(),
            Some("macro|record-owner@example.com".into())
        )
    );
    assert_eq!(revision(&pool).await, 1);
    // Its owner keeps it, so only teammates are told something was hidden.
    assert_eq!(member_revision(&app, "record-owner").await, json!(0));
    assert_eq!(member_revision(&app, "teammate").await, json!(1));
    hidden_from(&app, "teammate", "companies", ADDED_COMPANY).await;
    hidden_from(&app, "teammate", "contacts", PERSON_AT_ADDED_COMPANY).await;
    assert_eq!(
        visibility(&app, "record-owner", "contacts", PERSON_AT_ADDED_COMPANY).await,
        (
            StatusCode::OK,
            json!({"visibility": "private", "eligibility": "inherited", "authoring": true})
        )
    );
    let (status, body) = set_visibility(
        &app,
        "record-owner",
        "contacts",
        PERSON_AT_ADDED_COMPANY,
        "team",
        false,
    )
    .await;
    assert_eq!(
        (status, &body["code"]),
        (StatusCode::CONFLICT, &json!("inherited")),
        "{body}"
    );

    let (status, body) = set_visibility(
        &app,
        "record-owner",
        "companies",
        ADDED_COMPANY,
        "team",
        true,
    )
    .await;
    assert_eq!(
        (status, &body["code"]),
        (StatusCode::FORBIDDEN, &json!("private_records_unavailable")),
        "a program can't share it again either: {body}"
    );
    assert_eq!(
        set_visibility(
            &app,
            "record-owner",
            "companies",
            ADDED_COMPANY,
            "team",
            false
        )
        .await,
        (StatusCode::OK, team)
    );
    assert_eq!(revision(&pool).await, 1);
    assert_eq!(
        visibility(&app, "teammate", "companies", ADDED_COMPANY).await,
        (
            StatusCode::OK,
            json!({"visibility": "team", "eligibility": "noOwnershipEvidence", "authoring": true})
        )
    );
    assert_eq!(
        visibility(&app, "teammate", "contacts", PERSON_AT_ADDED_COMPANY)
            .await
            .0,
        StatusCode::OK
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/record_visibility.sql")
)]
async fn moving_a_team_person_under_your_private_company_takes_your_own_session(pool: PgPool) {
    let app = app(&pool);
    let move_under = |user: &'static str, person: Uuid, company: Uuid, program: bool| {
        let app = app.clone();
        async move {
            send(
                &app,
                user,
                "PUT",
                &format!("/contacts/{person}/company"),
                Some(json!({ "companyId": company })),
                program,
            )
            .await
        }
    };

    let (status, body) = move_under(
        "flag-off",
        PERSON_WHO_STAYS,
        FLAG_OFF_PRIVATE_COMPANY,
        false,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "private records off: {body}");
    let (status, body) =
        move_under("record-owner", PERSON_TO_MOVE, OWN_PRIVATE_COMPANY, true).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "a program: {body}");
    for person in [PERSON_WHO_STAYS, PERSON_TO_MOVE] {
        assert_eq!(
            stored(&pool, "crm_contacts", person).await,
            ("team".into(), None)
        );
        assert_eq!(
            visibility(&app, "teammate", "contacts", person).await.0,
            StatusCode::OK
        );
    }
    assert_eq!(revision(&pool).await, 0);

    let (status, body) =
        move_under("record-owner", PERSON_TO_MOVE, OWN_PRIVATE_COMPANY, false).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(revision(&pool).await, 1);
    assert_eq!(
        visibility(&app, "record-owner", "contacts", PERSON_TO_MOVE).await,
        (
            StatusCode::OK,
            json!({"visibility": "private", "eligibility": "inherited", "authoring": true})
        )
    );
    hidden_from(&app, "teammate", "contacts", PERSON_TO_MOVE).await;

    // Unlinking them shares them again, so it takes the same session.
    let unlink = format!("/contacts/{PERSON_TO_MOVE}/company");
    let (status, body) = send(&app, "record-owner", "DELETE", &unlink, None, true).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "a program unlinks: {body}");
    hidden_from(&app, "teammate", "contacts", PERSON_TO_MOVE).await;
    let (status, body) = send(&app, "record-owner", "DELETE", &unlink, None, false).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        visibility(&app, "teammate", "contacts", PERSON_TO_MOVE)
            .await
            .0,
        StatusCode::OK
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/record_visibility.sql")
)]
async fn no_program_or_service_decides_who_sees_a_record(pool: PgPool) {
    let app = app(&pool);
    for sender in [
        Sender::CodeMode("record-owner"),
        Sender::Agent("record-owner"),
        Sender::Sdk("record-owner"),
        Sender::Internal("record-owner"),
    ] {
        for (record, id) in [
            ("companies", ADDED_COMPANY),
            ("contacts", PERSON_AT_ADDED_COMPANY),
        ] {
            let uri = format!("/{record}/{id}/visibility");
            // It reads the record's visibility, but not what the owner's
            // decision rests on, and not as someone who could change it.
            assert_eq!(
                send_as(&app, sender, "GET", &uri, None).await,
                (
                    StatusCode::OK,
                    json!({"visibility": "team", "eligibility": null, "authoring": false})
                )
            );
            let (status, body) = send_as(
                &app,
                sender,
                "PUT",
                &uri,
                Some(json!({ "visibility": "private" })),
            )
            .await;
            assert_eq!(
                (status, &body["code"]),
                (StatusCode::FORBIDDEN, &json!("private_records_unavailable")),
                "{record}: {body}"
            );
        }
        let (status, body) = send_as(
            &app,
            sender,
            "PUT",
            &format!("/contacts/{PERSON_TO_MOVE}/company"),
            Some(json!({ "companyId": OWN_PRIVATE_COMPANY })),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "moving a person: {body}");
    }
    for id in [ADDED_COMPANY, OWN_PRIVATE_COMPANY] {
        assert_eq!(
            stored(&pool, "crm_companies", id).await.0,
            if id == ADDED_COMPANY {
                "team"
            } else {
                "private"
            }
        );
    }
    for id in [PERSON_AT_ADDED_COMPANY, PERSON_TO_MOVE] {
        assert_eq!(
            stored(&pool, "crm_contacts", id).await,
            ("team".into(), None)
        );
    }
    assert_eq!(revision(&pool).await, 0);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/record_visibility.sql")
)]
async fn a_change_tells_its_viewers_and_a_repeat_or_a_refusal_tells_no_one(pool: PgPool) {
    let changes = RecordedChanges::default();
    let app = app_telling(&pool, changes.clone());
    let company_and_person = vec![
        ChangedRecord::Company(ADDED_COMPANY),
        ChangedRecord::Contact(PERSON_AT_ADDED_COMPANY),
    ];

    for (user, program) in [("flag-off", false), ("record-owner", true)] {
        assert_eq!(
            set_visibility(&app, user, "companies", ADDED_COMPANY, "private", program)
                .await
                .0,
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(changes.take(), [], "a refused caller reads no one");

    assert_eq!(
        set_visibility(
            &app,
            "record-owner",
            "companies",
            ADDED_COMPANY,
            "private",
            false
        )
        .await
        .0,
        StatusCode::OK
    );
    // The company's viewers stand for its people's, who follow it.
    assert_eq!(
        changes.take(),
        [
            Told::ReadViewers(vec![ChangedRecord::Company(ADDED_COMPANY)]),
            Told::VisibilityChanged(company_and_person.clone()),
        ]
    );
    assert_eq!(
        set_visibility(
            &app,
            "record-owner",
            "companies",
            ADDED_COMPANY,
            "private",
            false
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        changes.take(),
        [Told::ReadViewers(vec![ChangedRecord::Company(
            ADDED_COMPANY
        )])],
        "asking again changes nothing, so no one is told"
    );
    assert_eq!(
        set_visibility(
            &app,
            "record-owner",
            "companies",
            ADDED_COMPANY,
            "team",
            false
        )
        .await
        .0,
        StatusCode::OK
    );
    // Sharing takes the record from no one, so no viewers are read first.
    assert_eq!(
        changes.take(),
        [Told::VisibilityChanged(company_and_person)]
    );

    assert_eq!(
        set_visibility(
            &app,
            "record-owner",
            "contacts",
            PERSON_WHO_STAYS,
            "private",
            false
        )
        .await
        .0,
        StatusCode::CONFLICT,
        "the owner neither added nor found this person"
    );
    assert_eq!(
        changes.take(),
        [Told::ReadViewers(vec![ChangedRecord::Contact(
            PERSON_WHO_STAYS
        )])],
        "a refusal on the record's facts tells no one"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/record_visibility.sql")
)]
async fn a_flag_that_cant_be_read_asks_for_a_retry_and_changes_no_one(pool: PgPool) {
    let app = gated_app(&pool, Arc::new(Unread), RecordedChanges::default());
    let unknown = json!("private_records_availability_unknown");
    let (status, body) = visibility(&app, "record-owner", "companies", ADDED_COMPANY).await;
    assert_eq!(
        (status, &body["code"]),
        (StatusCode::SERVICE_UNAVAILABLE, &unknown),
        "{body}"
    );
    let (status, body) = set_visibility(
        &app,
        "record-owner",
        "companies",
        ADDED_COMPANY,
        "private",
        false,
    )
    .await;
    assert_eq!(
        (status, &body["code"]),
        (StatusCode::SERVICE_UNAVAILABLE, &unknown),
        "{body}"
    );
    assert_eq!(
        stored(&pool, "crm_companies", ADDED_COMPANY).await,
        ("team".into(), None)
    );

    let move_to = |company: Uuid| {
        let app = app.clone();
        async move {
            send(
                &app,
                "record-owner",
                "PUT",
                &format!("/contacts/{PERSON_TO_MOVE}/company"),
                Some(json!({ "companyId": company })),
                false,
            )
            .await
        }
    };
    let (status, body) = move_to(OWN_PRIVATE_COMPANY).await;
    assert_eq!(
        status,
        StatusCode::SERVICE_UNAVAILABLE,
        "a move that makes them private: {body}"
    );
    assert_eq!(
        stored(&pool, "crm_contacts", PERSON_TO_MOVE).await,
        ("team".into(), None)
    );
    assert_eq!(revision(&pool).await, 0);
    let (status, body) = move_to(ADDED_COMPANY).await;
    assert_eq!(status, StatusCode::OK, "a move that changes no one: {body}");
}
