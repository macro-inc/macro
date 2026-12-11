//! A program reads Macro's sign-in emails redacted; a person reads them whole.

use super::context::AuthorizationService;
use super::hide_sign_in_emails_from_programs;
use axum::{Json, Router, body::Body, http::Request, routing::get};
use macro_auth::{
    macro_api_token::{EncodeMacroApiTokenArgs, encode_macro_api_token},
    middleware::decode_jwt::JwtValidationArgs,
};
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::MacroAuthJwtValidator,
    macro_authorization_outbound::PgUserApiKeyAuthorizationRepo,
    macro_authorization_outbound::PgUserApiKeyAuthorizer,
};

const PRIVATE: &str = include_str!(
    "../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.private.pem"
);
const PUBLIC: &str = include_str!(
    "../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.public.pem"
);

/// A message route answering with one of Macro's sign-in emails.
fn router() -> Router {
    router_with(
        sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(std::time::Duration::from_millis(200))
            .connect_lazy("postgres://nobody@127.0.0.1:1/none")
            .unwrap(),
    )
}

/// [`router`], resolving user API keys in `db`.
fn router_with(db: sqlx::PgPool) -> Router {
    let authorization = MacroAuthorizationState::new(Arc::new(AuthorizationService::new(
        MacroAuthJwtValidator::new(JwtValidationArgs::testing_macro_token("fixture", PUBLIC)),
        InternalAuthConfig {
            api_key: "test-internal-key".to_owned(),
            default_user_id: None,
        },
        macro_authorization_core::ports::NoBotAuthorizer,
        PgUserApiKeyAuthorizer::new(PgUserApiKeyAuthorizationRepo::new(db)),
    )));
    hide_sign_in_emails_from_programs(
        Router::new().route(
            "/email/messages/m1",
            get(|| async {
                Json(serde_json::json!({
                    "db_id": "m1",
                    "subject": "Log into Macro - 482913",
                    "from": {"email": "auth@macro.com", "name": "Macro"},
                    "body_text": "Here is your temporary login code: 482913",
                }))
            }),
        ),
        authorization,
    )
}

fn token(agent: Option<Uuid>, routine: Option<Uuid>) -> String {
    encode_macro_api_token(EncodeMacroApiTokenArgs {
        fusionauth_id: "fixture".into(),
        macro_user_id: "macro|owner@example.com".into(),
        organization_id: None,
        issuer: "fixture".into(),
        private_key: PRIVATE.into(),
        expiry_seconds: 60,
        agent_id: agent,
        agent_via: None,
        agent_correlation_id: None,
        agent_session_id: None,
        routine_id: routine,
        routine_run: None,
        agent_scope: None,
        artifact_id: None,
    })
    .unwrap()
}

async fn read(bearer: &str, code_execution: bool) -> String {
    let mut request =
        Request::get("/email/messages/m1").header("authorization", format!("Bearer {bearer}"));
    if code_execution {
        request = request.header(macro_authorization_inbound::CODE_EXECUTION_HEADER, "1");
    }
    send(request).await
}

async fn send(request: axum::http::request::Builder) -> String {
    let response = router()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    String::from_utf8_lossy(&body).into_owned()
}

#[tokio::test]
async fn a_program_never_reads_a_sign_in_code() {
    let person = token(None, None);
    for (program, body) in [
        (
            "an agent run",
            read(&token(Some(Uuid::from_u128(1)), None), false).await,
        ),
        (
            "an owner-identity routine run",
            read(&token(None, Some(Uuid::from_u128(2))), false).await,
        ),
        ("the code-mode runtime", read(&person, true).await),
    ] {
        assert!(!body.contains("482913"), "{program}: {body}");
        assert!(body.contains("\"db_id\":\"m1\""), "{program}: {body}");
    }
}

#[tokio::test]
async fn a_person_reads_their_sign_in_email() {
    let body = read(&token(None, None), false).await;
    assert!(body.contains("482913"), "{body}");
}

const MANAGER_KEY: &str = "mak_sign_in_email_manager";
const OWN_KEY: &str = "mak_sign_in_email_own";

/// The owner, an agent account holding an active manager grant for them
/// under `MANAGER_KEY`, claimed just now (its agent teammate on a team they
/// share, which a manager credential needs), and the owner's own API key `OWN_KEY`.
async fn insert_manager_grant(db: &sqlx::PgPool) {
    sqlx::raw_sql(&format!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
            ('00000000-0000-0000-0000-0000000000a1', 'owner@example.com', 'owner@example.com', 'stripe_owner'),
            ('00000000-0000-0000-0000-0000000000a2', 'agent@example.com', 'agent@example.com', 'stripe_agent');
        INSERT INTO "User" (id, email, macro_user_id) VALUES
            ('macro|owner@example.com', 'owner@example.com', '00000000-0000-0000-0000-0000000000a1'),
            ('macro|agent@example.com', 'agent@example.com', '00000000-0000-0000-0000-0000000000a2');
        INSERT INTO "UserApiKey" (id, name, user_id, hash) VALUES
            (gen_random_uuid(), 'own key', 'macro|owner@example.com', sha256('{OWN_KEY}'::bytea));
        INSERT INTO team (id, name, owner_id) VALUES
            ('00000000-0000-0000-0000-0000000000f1', 'Team', 'macro|owner@example.com');
        INSERT INTO team_user (user_id, team_id, team_role) VALUES
            ('macro|owner@example.com', '00000000-0000-0000-0000-0000000000f1', 'member'),
            ('macro|agent@example.com', '00000000-0000-0000-0000-0000000000f1', 'member');
        INSERT INTO team_agents (user_id, team_id, created_by, persona_seed) VALUES
            ('macro|agent@example.com', '00000000-0000-0000-0000-0000000000f1', 'macro|owner@example.com', '{{}}');
        INSERT INTO account_manager_grants
            (id, managed_user_id, manager_user_id, requested_by, status, key_hash,
             claimed_at)
        VALUES
            (gen_random_uuid(), 'macro|owner@example.com', 'macro|agent@example.com',
             'manager', 'active', sha256('{MANAGER_KEY}'::bytea), now());
        "#
    ))
    .execute(db)
    .await
    .unwrap();
}

async fn read_with_api_key(db: sqlx::PgPool, key: &str) -> String {
    let response = router_with(db)
        .oneshot(
            Request::get("/email/messages/m1")
                .header(macro_authorization_inbound::USER_API_KEY_HEADER, key)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    String::from_utf8_lossy(&body).into_owned()
}

/// An account manager's key authenticates as the owner, but another
/// account's agent holds it: it reads the sign-in email redacted, while the
/// owner's own API key reads it whole.
#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn an_account_manager_never_reads_a_sign_in_code(db: sqlx::PgPool) {
    insert_manager_grant(&db).await;

    let body = read_with_api_key(db.clone(), MANAGER_KEY).await;
    assert!(!body.contains("482913"), "{body}");
    assert!(body.contains("\"db_id\":\"m1\""), "{body}");

    let body = read_with_api_key(db, OWN_KEY).await;
    assert!(body.contains("482913"), "{body}");
}

const AGENT_KEY: &str = "mak_sign_in_email_agent";
const DELEGATED_GRANT: Uuid = Uuid::from_u128(0xd1);

/// The owner and agent of [`insert_manager_grant`], the agent's own API key
/// `AGENT_KEY`, and an active grant (no manager key) it acts through by
/// delegation, `DELEGATED_GRANT`, in place of the legacy grant (a pair has at
/// most one active grant).
async fn insert_delegated_grant(db: &sqlx::PgPool) {
    insert_manager_grant(db).await;
    sqlx::raw_sql(&format!(
        r#"
        DELETE FROM account_manager_grants;
        INSERT INTO "UserApiKey" (id, name, user_id, hash) VALUES
            (gen_random_uuid(), 'agent key', 'macro|agent@example.com', sha256('{AGENT_KEY}'::bytea));
        INSERT INTO account_manager_grants
            (id, managed_user_id, manager_user_id, requested_by, status, key_hash,
             claimed_at)
        VALUES
            ('{DELEGATED_GRANT}', 'macro|owner@example.com', 'macro|agent@example.com',
             'manager', 'active', NULL, now());
        "#
    ))
    .execute(db)
    .await
    .unwrap();
}

/// An agent acting for a person by delegation (its own key plus a grant it
/// holds) is a program: it never reads a sign-in code, exactly like a legacy
/// manager key.
#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn a_delegated_request_never_reads_a_sign_in_code(db: sqlx::PgPool) {
    insert_delegated_grant(&db).await;

    let response = router_with(db)
        .oneshot(
            Request::get("/email/messages/m1")
                .header(macro_authorization_inbound::USER_API_KEY_HEADER, AGENT_KEY)
                .header(
                    macro_auth::credential::ACCOUNT_MANAGER_GRANT_HEADER,
                    DELEGATED_GRANT.to_string(),
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = String::from_utf8_lossy(&body);
    assert!(!body.contains("482913"), "{body}");
    assert!(body.contains("\"db_id\":\"m1\""), "{body}");
}
