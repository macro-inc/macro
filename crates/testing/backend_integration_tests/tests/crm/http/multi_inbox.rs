//! End-to-end HTTP, domain service, and PostgreSQL coverage for secondary
//! mailboxes and promoted shared inboxes behind `enable-crm-multi-inbox`.

use crate::company_test_fixtures::{
    email_thread_allowed as allowed, insert_email_link, insert_interaction,
    seed_email_privacy as setup,
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode},
    routing::{get, post},
};
use chrono::Utc;
use crm_core::{
    email_policy_api::SelectiveEmailGate,
    email_privacy::MultiInboxEmailGate,
    mailbox_removal::service::MailboxRemovalRepository,
    service::{CrmService, CrmServiceImpl},
};
use crm_inbound::axum_router::{CrmRouterState, email_policy, email_privacy};
use crm_outbound::{
    companies_repo::CompaniesRepositoryImpl, no_op_resolver::NoOpCompanyMetadataResolver,
};
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use macro_authorization_core::{
    models::{
        CredentialOrigin, InternalAuthConfig, MacroAuthorizationError, ValidatedCredential,
        ValidatedIdentity,
    },
    ports::{JwtValidator, NoBotAuthorizer, NoUserApiKeyAuthorizer},
    service::MacroAuthorizationServiceImpl,
};
use macro_authorization_inbound::MacroAuthorizationState;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use serde_json::{Value, json};
use sqlx::PgPool;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tower::ServiceExt;
use uuid::Uuid;

const OWNER: &str = "macro|owner@example.com";
const ADMIN: &str = "macro|admin@example.com";
const MEMBER: &str = "macro|member@example.com";
const OTHER_MEMBER: &str = "macro|other@example.com";
const SHARED_MACRO: &str = "macro|sales@sharedbiz.example";

#[derive(Debug)]
struct AlwaysSelective;

#[async_trait::async_trait]
impl SelectiveEmailGate for AlwaysSelective {
    async fn enabled_for(&self, _: macro_user_id::user_id::MacroUserIdStr<'_>) -> bool {
        true
    }
}

#[derive(Debug)]
struct MultiInboxRollout(Arc<AtomicBool>);

#[async_trait::async_trait]
impl MultiInboxEmailGate for MultiInboxRollout {
    async fn enabled_for(&self, _: macro_user_id::user_id::MacroUserIdStr<'_>) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Clone)]
struct FixtureCredential;

impl JwtValidator for FixtureCredential {
    fn validate_credential(
        &self,
        token: &str,
    ) -> Result<ValidatedCredential, rootcause::Report<MacroAuthorizationError>> {
        let user = match token {
            "owner" => OWNER,
            "admin" => ADMIN,
            "member" => MEMBER,
            "other_member" => OTHER_MEMBER,
            _ => {
                return Err(rootcause::Report::new(
                    MacroAuthorizationError::InvalidCredentials,
                ));
            }
        };
        Ok(ValidatedCredential {
            origin: CredentialOrigin::Session,
            identity: ValidatedIdentity {
                agent_id: None,
                agent_via: None,
                routine_id: None,
                artifact_id: None,
                user_id: user.into(),
                fusion_user_id: "fixture".into(),
                organization_id: None,
                permissions: None,
            },
        })
    }
}

fn build_app(pool: &PgPool, multi_inbox: Arc<AtomicBool>) -> Router {
    let service = Arc::new(
        CrmServiceImpl::new(
            CompaniesRepositoryImpl::new(pool.clone()),
            NoOpCompanyMetadataResolver,
        )
        .with_selective_email_gate(Arc::new(AlwaysSelective))
        .with_multi_inbox_email_gate(Arc::new(MultiInboxRollout(multi_inbox))),
    );
    let state = CrmRouterState {
        service,
        stage_service: Arc::new(()),
        entity_access_service: Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
            pool.clone(),
        ))),
        authorization_state: MacroAuthorizationState::new(Arc::new(
            MacroAuthorizationServiceImpl::new(
                FixtureCredential,
                InternalAuthConfig {
                    api_key: "fixture-only".into(),
                    default_user_id: None,
                },
                NoBotAuthorizer,
                NoUserApiKeyAuthorizer,
            ),
        )),
    };
    Router::new()
        .route(
            "/crm/email-privacy",
            get(email_privacy::get_handler::<_, (), _, _>)
                .put(email_privacy::update_handler::<_, (), _, _>),
        )
        .route(
            "/crm/email-privacy/policy",
            get(email_policy::get_handler::<_, (), _, _>)
                .put(email_policy::update_handler::<_, (), _, _>),
        )
        .route(
            "/crm/email-privacy/policy/validate",
            post(email_policy::validate_handler::<_, (), _, _>),
        )
        .route(
            "/crm/email-privacy/policy/history",
            get(email_policy::history_handler::<_, (), _, _>),
        )
        .route(
            "/crm/email-privacy/policy/preview",
            get(email_policy::preview_handler::<_, (), _, _>)
                .post(email_policy::start_preview_handler::<_, (), _, _>),
        )
        .with_state(state)
}

async fn send(
    app: &Router,
    user: &str,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header("authorization", format!("Bearer {user}"));
    let payload = if let Some(body) = body {
        builder = builder.header("content-type", "application/json");
        Body::from(body.to_string())
    } else {
        Body::empty()
    };
    let response = app
        .clone()
        .oneshot(builder.body(payload).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 256 * 1024).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn seed_user(pool: &PgPool, team: Uuid, user_id: &str, role: &str) -> anyhow::Result<()> {
    let macro_uuid = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
        macro_uuid,
        user_id
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
        user_id,
        macro_uuid
    )
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, $3::team_role)",
    )
    .bind(team)
    .bind(user_id)
    .bind(role)
    .execute(pool)
    .await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn secondary_mailbox_rollout_consent_policy_preview_domains_and_stop(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (repo, team, primary_link) = setup(&pool).await?;
    seed_user(&pool, team, MEMBER, "member").await?;
    let member_link = insert_email_link(&pool, MEMBER, "member@example.com").await?;
    let secondary_link = insert_email_link(&pool, OWNER, "sidebiz@example.org").await?;

    let multi_inbox = Arc::new(AtomicBool::new(false));
    let app = build_app(&pool, multi_inbox.clone());

    // Flag OFF: primary can enable; secondary cannot enable or author/preview.
    let (status, settings) = send(&app, "owner", Method::GET, "/crm/email-privacy", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(settings["multi_inbox_available"], false);
    let mailboxes = settings["mailboxes"].as_array().unwrap();
    assert_eq!(mailboxes.len(), 2);
    assert_eq!(mailboxes[0]["link_id"], primary_link.to_string());
    assert_eq!(mailboxes[0]["is_primary"], true);
    assert_eq!(mailboxes[0]["can_enable"], true);
    assert_eq!(mailboxes[1]["link_id"], secondary_link.to_string());
    assert_eq!(mailboxes[1]["is_primary"], false);
    assert_eq!(mailboxes[1]["can_enable"], false);

    assert_eq!(
        send(
            &app,
            "owner",
            Method::PUT,
            "/crm/email-privacy",
            Some(json!({"action": "set_consent", "enabled": true, "link_id": secondary_link})),
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );

    let (status, secondary_policy) = send(
        &app,
        "owner",
        Method::GET,
        &format!("/crm/email-privacy/policy?link_id={secondary_link}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(secondary_policy["authoring_available"], false);
    assert!(secondary_policy["token"].is_null());

    // Capture a valid policy token with the flag briefly on, then turn the flag
    // back off and verify PUT /policy and POST /policy/preview both return 403.
    multi_inbox.store(true, Ordering::SeqCst);
    let (_, enabled_view) = send(
        &app,
        "owner",
        Method::GET,
        &format!("/crm/email-privacy/policy?link_id={secondary_link}"),
        None,
    )
    .await;
    let initial_token = enabled_view["token"].clone();
    assert!(!initial_token.is_null());
    multi_inbox.store(false, Ordering::SeqCst);
    assert_eq!(
        send(
            &app,
            "owner",
            Method::PUT,
            &format!("/crm/email-privacy/policy?link_id={secondary_link}"),
            Some(json!({
                "link_id": secondary_link,
                "request_id": Uuid::now_v7(),
                "if_policy": initial_token,
                "change": { "action": "enable_all" }
            })),
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(
            &app,
            "owner",
            Method::POST,
            &format!("/crm/email-privacy/policy/preview?link_id={secondary_link}"),
            Some(json!({
                "link_id": secondary_link,
                "if_policy": initial_token,
                "rules": { "schema_version": 1, "include": [{ "kind": "domain", "domain": "partner.example" }] }
            })),
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );

    // Flag ON control: secondary preview creation succeeds for secondary_link.
    multi_inbox.store(true, Ordering::SeqCst);
    let (status, preview_created) = send(
        &app,
        "owner",
        Method::POST,
        &format!("/crm/email-privacy/policy/preview?link_id={secondary_link}"),
        Some(json!({
            "link_id": secondary_link,
            "if_policy": initial_token,
            "rules": { "schema_version": 1, "include": [{ "kind": "domain", "domain": "partner.example" }] }
        })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "flag-on secondary preview: {preview_created}"
    );
    let preview_id = Uuid::parse_str(
        preview_created["preview_id"]
            .as_str()
            .expect("preview_id in response"),
    )?;
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT preview_id FROM crm_email_policy_previews WHERE team_id = $1 AND link_id = $2",
            team,
            secondary_link
        )
        .fetch_one(&pool)
        .await?,
        preview_id,
        "flag-on preview must be persisted under secondary_link"
    );
    multi_inbox.store(false, Ordering::SeqCst);

    // Primary still enables normally while flag is OFF.
    assert_eq!(
        send(
            &app,
            "owner",
            Method::PUT,
            "/crm/email-privacy",
            Some(json!({"action": "set_consent", "enabled": true, "link_id": primary_link})),
        )
        .await
        .0,
        StatusCode::OK
    );

    // Flag ON: secondary can enable via set_consent and initializes modern work.
    multi_inbox.store(true, Ordering::SeqCst);
    let (status, updated) = send(
        &app,
        "owner",
        Method::PUT,
        "/crm/email-privacy",
        Some(json!({"action": "set_consent", "enabled": true, "link_id": secondary_link})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["multi_inbox_available"], true);
    assert_eq!(updated["mailboxes"][1]["enabled"], true);
    assert_eq!(updated["mailboxes"][1]["can_enable"], true);

    let secondary_row = sqlx::query!(
        "SELECT enabled, consent_incarnation, owner_kind FROM crm_email_consent WHERE team_id = $1 AND link_id = $2",
        team,
        secondary_link
    )
    .fetch_one(&pool)
    .await?;
    assert!(secondary_row.enabled);
    assert!(
        secondary_row.consent_incarnation.is_some(),
        "secondary opt-in must initialize consent_incarnation for per-link policy work"
    );
    assert_eq!(secondary_row.owner_kind, "member");
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM crm_email_policy_work WHERE team_id = $1 AND link_id = $2",
            team,
            secondary_link
        )
        .fetch_one(&pool)
        .await?,
        Some(1)
    );

    // consent_only reports both shared_link_ids.
    let (status, consent) = send(
        &app,
        "owner",
        Method::GET,
        "/crm/email-privacy?consent_only=true",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let mut shared_ids: Vec<String> = consent["shared_link_ids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    shared_ids.sort();
    let mut expected_ids = vec![primary_link.to_string(), secondary_link.to_string()];
    expected_ids.sort();
    assert_eq!(shared_ids, expected_ids);

    // Own-domain isolation:
    // 1) Owner's primary and secondary skip colleagues at otherbiz.example AND owner's own addresses.
    // 2) Member's primary CAN populate contacts at otherbiz.example (not internal to the whole team).
    assert_eq!(
        send(
            &app,
            "member",
            Method::PUT,
            "/crm/email-privacy",
            Some(json!({"action": "set_consent", "enabled": true, "link_id": member_link})),
        )
        .await
        .0,
        StatusCode::OK
    );
    let now = Utc::now();
    insert_interaction(&pool, primary_link, "colleague@example.org", now, true).await?;
    insert_interaction(&pool, secondary_link, "colleague@example.org", now, true).await?;
    insert_interaction(&pool, secondary_link, "owner@example.com", now, true).await?;
    insert_interaction(&pool, member_link, "colleague@example.org", now, true).await?;

    let svc = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver);
    svc.populate_contact(
        &team,
        &primary_link,
        "owner@example.com",
        "colleague@example.org",
        None,
        now,
        now,
        true,
    )
    .await?;
    svc.populate_contact(
        &team,
        &secondary_link,
        "sidebiz@example.org",
        "owner@example.com",
        None,
        now,
        now,
        true,
    )
    .await?;
    assert_eq!(
        sqlx::query_scalar!("SELECT COUNT(*) FROM crm_contacts WHERE team_id = $1", team)
            .fetch_one(&pool)
            .await?,
        Some(0),
        "owner's own mailboxes must never populate owner's secondary domain or own address"
    );

    svc.populate_contact(
        &team,
        &member_link,
        "member@example.com",
        "colleague@example.org",
        None,
        now,
        now,
        true,
    )
    .await?;
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM crm_contacts WHERE team_id = $1 AND email = 'colleague@example.org'",
            team
        )
        .fetch_one(&pool)
        .await?,
        Some(1),
        "teammate's mailbox must still populate contacts on another member's secondary domain"
    );

    // Team domain block guard refuses blocking example.org while secondary shares.
    assert_eq!(
        send(
            &app,
            "owner",
            Method::PUT,
            "/crm/email-privacy",
            Some(json!({"action": "add_domain", "scope": "team", "domain": "example.org"})),
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );

    // Query/body link_id mismatch on policy write returns 400.
    let (_, sec_view) = send(
        &app,
        "owner",
        Method::GET,
        &format!("/crm/email-privacy/policy?link_id={secondary_link}"),
        None,
    )
    .await;
    assert_eq!(
        send(
            &app,
            "owner",
            Method::PUT,
            &format!("/crm/email-privacy/policy?link_id={secondary_link}"),
            Some(json!({
                "link_id": primary_link,
                "request_id": Uuid::now_v7(),
                "if_policy": sec_view["token"],
                "change": {
                    "action": "replace_rules",
                    "rules": { "schema_version": 1, "include": [{ "kind": "domain", "domain": "partner.example" }] }
                }
            })),
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );

    // Selective rules on secondary leave primary in all-mail mode.
    let (status, sel_outcome) = send(
        &app,
        "owner",
        Method::PUT,
        &format!("/crm/email-privacy/policy?link_id={secondary_link}"),
        Some(json!({
            "link_id": secondary_link,
            "request_id": Uuid::now_v7(),
            "if_policy": sec_view["token"],
            "change": {
                "action": "replace_rules",
                "rules": { "schema_version": 1, "include": [{ "kind": "domain", "domain": "partner.example" }] }
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{sel_outcome}");
    assert_eq!(sel_outcome["mode"], "selected");
    assert_eq!(sel_outcome["enabled"], true);

    let (_, pri_view) = send(
        &app,
        "owner",
        Method::GET,
        &format!("/crm/email-privacy/policy?link_id={primary_link}"),
        None,
    )
    .await;
    assert_eq!(pri_view["mode"], "all");
    assert_eq!(pri_view["enabled"], true);

    // Turning flag OFF still lets owner inspect & withdraw secondary without touching primary.
    multi_inbox.store(false, Ordering::SeqCst);
    let (status, withdraw_outcome) = send(
        &app,
        "owner",
        Method::PUT,
        &format!("/crm/email-privacy/policy?link_id={secondary_link}"),
        Some(json!({
            "link_id": secondary_link,
            "request_id": Uuid::now_v7(),
            "if_policy": sel_outcome["token"],
            "change": { "action": "withdraw" }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{withdraw_outcome}");
    assert_eq!(withdraw_outcome["enabled"], false);

    // Primary is still sharing; team can now block otherbiz.example because secondary stopped.
    assert!(
        sqlx::query_scalar!(
            "SELECT enabled FROM crm_email_consent WHERE team_id = $1 AND link_id = $2",
            team,
            primary_link
        )
        .fetch_one(&pool)
        .await?
    );
    assert_eq!(
        send(
            &app,
            "owner",
            Method::PUT,
            "/crm/email-privacy",
            Some(json!({"action": "add_domain", "scope": "team", "domain": "example.org"})),
        )
        .await
        .0,
        StatusCode::OK
    );

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn promoted_shared_inbox_permissions_enrollment_policy_and_stop(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (repo, team, primary_link) = setup(&pool).await?;
    seed_user(&pool, team, ADMIN, "admin").await?;
    seed_user(&pool, team, MEMBER, "member").await?;
    seed_user(&pool, team, OTHER_MEMBER, "member").await?;

    // Mint promoted shared mailbox + link + connect owner and member (NOT admin).
    let shared_uuid = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
        shared_uuid,
        SHARED_MACRO
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
        SHARED_MACRO,
        shared_uuid
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)",
        SHARED_MACRO
    )
    .execute(&pool)
    .await?;
    let shared_link = insert_email_link(&pool, SHARED_MACRO, "sales@sharedbiz.example").await?;
    for delegate in [OWNER, MEMBER] {
        sqlx::query!(
            r#"INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
               VALUES ($1, $2, $3)"#,
            delegate,
            SHARED_MACRO,
            shared_link
        )
        .execute(&pool)
        .await?;
    }
    let shared_thread = insert_interaction(
        &pool,
        shared_link,
        "prospect@partner.example",
        Utc::now(),
        true,
    )
    .await?;

    // Plant a stale disabled pre-promotion 'member' consent slot on (team, shared_link)
    // to verify shared enrollment replaces it cleanly.
    sqlx::query!(
        r#"INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled)
           VALUES ($1, $2, 'member', $3, FALSE)"#,
        team,
        OWNER,
        shared_link
    )
    .execute(&pool)
    .await?;

    let multi_inbox = Arc::new(AtomicBool::new(false));
    let app = build_app(&pool, multi_inbox.clone());

    // Flag OFF: un-enrolled shared inbox is hidden and enrollment is forbidden.
    let (_, owner_settings) = send(&app, "owner", Method::GET, "/crm/email-privacy", None).await;
    assert_eq!(owner_settings["shared_inboxes"], json!([]));
    assert_eq!(
        send(
            &app,
            "owner",
            Method::PUT,
            "/crm/email-privacy",
            Some(json!({"action": "set_consent", "enabled": true, "link_id": shared_link})),
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );

    // Flag ON: only connected admin/owner sees un-enrolled shared inbox & can enroll it.
    multi_inbox.store(true, Ordering::SeqCst);
    let (_, owner_settings) = send(&app, "owner", Method::GET, "/crm/email-privacy", None).await;
    assert_eq!(
        owner_settings["shared_inboxes"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        owner_settings["shared_inboxes"][0]["link_id"],
        shared_link.to_string()
    );
    assert_eq!(owner_settings["shared_inboxes"][0]["can_manage"], true);
    assert_eq!(owner_settings["shared_inboxes"][0]["can_stop"], false);

    let (_, admin_settings) = send(&app, "admin", Method::GET, "/crm/email-privacy", None).await;
    assert_eq!(admin_settings["shared_inboxes"], json!([]));
    let (_, member_settings) = send(&app, "member", Method::GET, "/crm/email-privacy", None).await;
    assert_eq!(member_settings["shared_inboxes"], json!([]));

    // Non-admin connected member and non-connected admin cannot enroll.
    assert_eq!(
        send(
            &app,
            "member",
            Method::PUT,
            "/crm/email-privacy",
            Some(json!({"action": "set_consent", "enabled": true, "link_id": shared_link})),
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(
            &app,
            "admin",
            Method::PUT,
            "/crm/email-privacy",
            Some(json!({"action": "set_consent", "enabled": true, "link_id": shared_link})),
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );

    // Connected owner enrolls sales@; stale 'member' row is replaced cleanly with 'shared'.
    assert!(!allowed(&pool, team, shared_thread).await?);
    let (status, enrolled) = send(
        &app,
        "owner",
        Method::PUT,
        "/crm/email-privacy",
        Some(json!({"action": "set_consent", "enabled": true, "link_id": shared_link})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(enrolled["shared_inboxes"][0]["enabled"], true);
    assert_eq!(enrolled["shared_inboxes"][0]["can_manage"], true);
    assert_eq!(enrolled["shared_inboxes"][0]["can_stop"], true);
    assert!(allowed(&pool, team, shared_thread).await?);

    // Team domain block guard refuses blocking sharedbiz.example while sales@ shares.
    assert_eq!(
        send(
            &app,
            "owner",
            Method::PUT,
            "/crm/email-privacy",
            Some(json!({"action": "add_domain", "scope": "team", "domain": "sharedbiz.example"})),
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );

    // Visibility & permissions once enrolled:
    // - non-connected admin sees it with can_manage=false, can_stop=true
    // - connected member sees it with can_manage=false, can_stop=false, and in shared_link_ids
    let (_, admin_settings) = send(&app, "admin", Method::GET, "/crm/email-privacy", None).await;
    assert_eq!(admin_settings["shared_inboxes"][0]["enabled"], true);
    assert_eq!(admin_settings["shared_inboxes"][0]["is_connected"], false);
    assert_eq!(admin_settings["shared_inboxes"][0]["can_manage"], false);
    assert_eq!(admin_settings["shared_inboxes"][0]["can_stop"], true);

    let (_, member_settings) = send(&app, "member", Method::GET, "/crm/email-privacy", None).await;
    assert_eq!(member_settings["shared_inboxes"][0]["enabled"], true);
    assert_eq!(member_settings["shared_inboxes"][0]["is_connected"], true);
    assert_eq!(member_settings["shared_inboxes"][0]["can_manage"], false);
    assert_eq!(member_settings["shared_inboxes"][0]["can_stop"], false);
    let (_, member_consent) = send(
        &app,
        "member",
        Method::GET,
        "/crm/email-privacy?consent_only=true",
        None,
    )
    .await;
    assert_eq!(member_consent["shared_link_ids"], json!([shared_link]));

    // Scoped consent_only=true&link_id=<shared_link> and full /crm/email-privacy:
    // - non-connected non-admin member learns nothing about the team's shared inbox enrollment
    // - non-connected admin and connected member both see enabled=true
    let (status, other_full) = send(
        &app,
        "other_member",
        Method::GET,
        "/crm/email-privacy",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        other_full["shared_inboxes"].as_array().map(Vec::len),
        Some(0),
        "unconnected non-admin must not see enrolled shared inboxes in full settings: {other_full}"
    );
    let (status, other_scoped) = send(
        &app,
        "other_member",
        Method::GET,
        &format!("/crm/email-privacy?consent_only=true&link_id={shared_link}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(other_scoped["mailbox_link_id"].is_null());
    assert_eq!(other_scoped["enabled"], false);

    let (status, admin_scoped) = send(
        &app,
        "admin",
        Method::GET,
        &format!("/crm/email-privacy?consent_only=true&link_id={shared_link}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(admin_scoped["mailbox_link_id"], shared_link.to_string());
    assert_eq!(admin_scoped["enabled"], true);

    let (status, member_scoped) = send(
        &app,
        "member",
        Method::GET,
        &format!("/crm/email-privacy?consent_only=true&link_id={shared_link}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(member_scoped["mailbox_link_id"], shared_link.to_string());
    assert_eq!(member_scoped["enabled"], true);

    // Connected owner switches shared inbox to selective mode; audit records actor_user_id = OWNER.
    let (status, shared_view) = send(
        &app,
        "owner",
        Method::GET,
        &format!("/crm/email-privacy/policy?link_id={shared_link}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, selected) = send(
        &app,
        "owner",
        Method::PUT,
        &format!("/crm/email-privacy/policy?link_id={shared_link}"),
        Some(json!({
            "link_id": shared_link,
            "request_id": Uuid::now_v7(),
            "if_policy": shared_view["token"],
            "change": {
                "action": "replace_rules",
                "rules": { "schema_version": 1, "include": [{ "kind": "domain", "domain": "partner.example" }] }
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{selected}");
    assert_eq!(selected["mode"], "selected");
    assert!(allowed(&pool, team, shared_thread).await?);

    let audit_actor: Option<String> = sqlx::query_scalar!(
        "SELECT actor_user_id FROM crm_email_policy_audit WHERE team_id = $1 AND link_id = $2 ORDER BY event_id DESC LIMIT 1",
        team,
        shared_link
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(audit_actor.as_deref(), Some(OWNER));

    // Shared mailboxes list includes primary (if sharing) + shared inbox with is_shared_inbox=true.
    assert_eq!(
        send(
            &app,
            "owner",
            Method::PUT,
            "/crm/email-privacy",
            Some(json!({"action": "set_consent", "enabled": true, "link_id": primary_link})),
        )
        .await
        .0,
        StatusCode::OK
    );
    let listed = repo.shared_mailboxes(team).await?;
    assert_eq!(listed.len(), 2);
    let shared_entry = listed
        .iter()
        .find(|m| m.link_id == shared_link)
        .expect("shared inbox listed");
    assert!(shared_entry.is_shared_inbox);
    assert!(shared_entry.sharing);

    // Non-connected admin can inspect & view history, cannot edit rules, CAN stop even with flag OFF.
    assert_eq!(
        send(
            &app,
            "admin",
            Method::GET,
            &format!("/crm/email-privacy/policy?link_id={shared_link}"),
            None,
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        send(
            &app,
            "admin",
            Method::GET,
            &format!("/crm/email-privacy/policy/history?link_id={shared_link}"),
            None,
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        send(
            &app,
            "admin",
            Method::PUT,
            &format!("/crm/email-privacy/policy?link_id={shared_link}"),
            Some(json!({
                "link_id": shared_link,
                "request_id": Uuid::now_v7(),
                "if_policy": selected["token"],
                "change": { "action": "enable_all" }
            })),
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    // Member cannot inspect or stop shared inbox.
    assert_eq!(
        send(
            &app,
            "member",
            Method::GET,
            &format!("/crm/email-privacy/policy?link_id={shared_link}"),
            None,
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(
            &app,
            "member",
            Method::PUT,
            "/crm/email-privacy",
            Some(json!({"action": "set_consent", "enabled": false, "link_id": shared_link})),
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );

    // Flag OFF: non-connected admin can still stop the enrolled shared inbox.
    // Attribute a contact source to shared_link first so we can verify that even
    // after stopping AND detaching all delegates, the orphaned shared inbox stays
    // visible in shared_mailboxes(team) for admin removal.
    let contact_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_contacts (id, team_id, email, first_interaction, last_interaction) VALUES ($1, $2, 'prospect@example.net', now(), now())",
        contact_id,
        team
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO crm_contact_sources (contact_id, link_id) VALUES ($1, $2)",
        contact_id,
        shared_link
    )
    .execute(&pool)
    .await?;

    multi_inbox.store(false, Ordering::SeqCst);
    assert_eq!(
        send(
            &app,
            "admin",
            Method::PUT,
            "/crm/email-privacy",
            Some(json!({"action": "set_consent", "enabled": false, "link_id": shared_link})),
        )
        .await
        .0,
        StatusCode::OK
    );
    assert!(!allowed(&pool, team, shared_thread).await?);

    // Detach every team delegate from the promoted shared inbox: it must still
    // appear in shared_mailboxes (with sharing=false, is_shared_inbox=true) so
    // admins can remove the contacts it contributed.
    sqlx::query!(
        "DELETE FROM macro_user_links WHERE link_id = $1",
        shared_link
    )
    .execute(&pool)
    .await?;
    let listed_orphaned = repo.shared_mailboxes(team).await?;
    let orphaned_entry = listed_orphaned
        .iter()
        .find(|m| m.link_id == shared_link)
        .expect("orphaned shared inbox with contributed contacts stays listed");
    assert!(orphaned_entry.is_shared_inbox);
    assert!(!orphaned_entry.sharing);
    let single_orphaned = repo
        .shared_mailbox(team, shared_link)
        .await?
        .expect("single-link lookup returns orphaned shared inbox");
    assert!(single_orphaned.is_shared_inbox);
    assert!(!single_orphaned.sharing);

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn omitting_link_id_without_healthy_primary_never_falls_back_to_secondary(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_repo, team, primary_link) = setup(&pool).await?;
    let secondary_link = insert_email_link(&pool, OWNER, "sidebiz@example.org").await?;

    let multi_inbox = Arc::new(AtomicBool::new(true));
    let app = build_app(&pool, multi_inbox.clone());

    // Opt in the secondary mailbox while the flag is ON.
    assert_eq!(
        send(
            &app,
            "owner",
            Method::PUT,
            "/crm/email-privacy",
            Some(json!({"action": "set_consent", "enabled": true, "link_id": secondary_link})),
        )
        .await
        .0,
        StatusCode::OK
    );

    // Remove the primary link so owner has no primary mailbox at all, and check
    // omitted-link_id primary-only defaults in BOTH flag-on and flag-off states.
    sqlx::query!("DELETE FROM email_links WHERE id = $1", primary_link)
        .execute(&pool)
        .await?;
    for flag_enabled in [true, false] {
        multi_inbox.store(flag_enabled, Ordering::SeqCst);

        // Omitting link_id on GET /policy must NOT resolve to the secondary consent row.
        let (status, policy_view) = send(
            &app,
            "owner",
            Method::GET,
            "/crm/email-privacy/policy",
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            policy_view["link_id"].is_null(),
            "default link resolution must stay primary-only (flag={flag_enabled}): {policy_view}"
        );
        assert_eq!(policy_view["enabled"], false);

        // Omitting link_id on set_consent=false must NOT withdraw the secondary mailbox.
        assert_eq!(
            send(
                &app,
                "owner",
                Method::PUT,
                "/crm/email-privacy",
                Some(json!({"action": "set_consent", "enabled": false})),
            )
            .await
            .0,
            StatusCode::OK
        );
        assert!(
            sqlx::query_scalar!(
                "SELECT enabled FROM crm_email_consent WHERE team_id = $1 AND link_id = $2",
                team,
                secondary_link
            )
            .fetch_one(&pool)
            .await?,
            "legacy link_id=None withdraw must leave secondary mailbox untouched (flag={flag_enabled})"
        );
    }

    Ok(())
}
