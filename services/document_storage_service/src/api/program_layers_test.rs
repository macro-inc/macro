//! The layers that keep programs from reading sign-in codes see an account
//! manager's key as a program, and the person's own key as the person.

use super::context::AuthorizationService;
use super::{hide_sign_in_emails_from_programs, refuse_programs};
use axum::{
    Json, Router,
    body::Body,
    http::{Request, StatusCode},
    routing::get,
};
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use std::sync::Arc;
use tower::ServiceExt;
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::MacroAuthJwtValidator,
    macro_authorization_outbound::PgUserApiKeyAuthorizationRepo,
    macro_authorization_outbound::PgUserApiKeyAuthorizer,
};

const PUBLIC: &str = include_str!(
    "../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.public.pem"
);
const MANAGER_KEY: &str = "mak_dss_program_layers_manager";
const OWN_KEY: &str = "mak_dss_program_layers_own";

fn authorization(db: sqlx::PgPool) -> MacroAuthorizationState<AuthorizationService> {
    MacroAuthorizationState::new(Arc::new(AuthorizationService::new(
        MacroAuthJwtValidator::new(JwtValidationArgs::testing_macro_token("fixture", PUBLIC)),
        InternalAuthConfig {
            api_key: "test-internal-key".to_owned(),
            default_user_id: None,
        },
        macro_authorization_core::ports::NoBotAuthorizer,
        PgUserApiKeyAuthorizer::new(PgUserApiKeyAuthorizationRepo::new(db)),
    )))
}

/// An item route answering with one of Macro's sign-in emails, and a
/// GraphQL route standing in for the one programs are refused.
fn router(db: sqlx::PgPool) -> Router {
    let authorization = authorization(db);
    hide_sign_in_emails_from_programs(
        Router::new().route(
            "/items",
            get(|| async {
                Json(serde_json::json!({
                    "items": [{
                        "type": "email",
                        "db_id": "m1",
                        "subject": "Log into Macro - 482913",
                        "from": {"email": "noreply@macro.local", "name": "Macro"},
                        "body_text": "Here is your temporary login code: 482913",
                    }],
                }))
            }),
        ),
        &authorization,
    )
    .merge(refuse_programs(
        Router::new().route("/graphql", get(|| async { "graphql" })),
        &authorization,
    ))
}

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

async fn get_with_api_key(db: sqlx::PgPool, uri: &str, key: &str) -> (StatusCode, String) {
    let response = router(db)
        .oneshot(
            Request::get(uri)
                .header(macro_authorization_inbound::USER_API_KEY_HEADER, key)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&body).into_owned())
}

/// An account manager's key authenticates as the owner, but another
/// account's agent holds it: it reads workspace items with sign-in emails
/// redacted and is refused GraphQL, which no rewrite can redact. The owner's
/// own API key reads both as before.
#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn an_account_manager_reads_items_redacted_and_no_graphql(db: sqlx::PgPool) {
    insert_manager_grant(&db).await;

    let (status, body) = get_with_api_key(db.clone(), "/items", MANAGER_KEY).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!body.contains("482913"), "{body}");
    assert!(body.contains("\"db_id\":\"m1\""), "{body}");
    let (status, body) = get_with_api_key(db.clone(), "/graphql", MANAGER_KEY).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");

    let (status, body) = get_with_api_key(db.clone(), "/items", OWN_KEY).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("482913"), "{body}");
    let (status, body) = get_with_api_key(db, "/graphql", OWN_KEY).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}
