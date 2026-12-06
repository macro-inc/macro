//! The suggestion router over the Postgres-backed service.

mod support;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_uuid::Uuid;
use model_user::UserContext;
use rootcause::Report;
use sqlx::PgPool;
use support::{OWNER, entity_suggestion, harness};
use tower::ServiceExt;
use {
    macro_authorization_core::models::InternalIdentityClaims,
    macro_authorization_core::models::MacroAuthorizationError,
    macro_authorization_core::models::ValidatedCredential,
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationState,
};
use {
    suggestions_inbound::router::SuggestionRouterState,
    suggestions_inbound::router::suggestion_router,
};

/// Every bearer token is the owner's own session.
#[derive(Clone)]
struct Owner;

impl MacroAuthorizationService for Owner {
    async fn authorize(&self, _: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        Ok(UserContext {
            user_id: OWNER.to_owned(),
            fusion_user_id: "owner".to_owned(),
            ..Default::default()
        })
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        self.authorize(jwt).await.map(ValidatedCredential::session)
    }

    async fn authorize_internal(
        &self,
        _: &str,
        _: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_person_themself_cannot_attach_a_draft(pool: PgPool) {
    let h = harness(pool, true).await;
    let session = h.session(OWNER, "suggestions").await;
    let suggestion = h
        .suggest(session, entity_suggestion("thread:reply"))
        .await
        .suggestion
        .unwrap();
    let app: Router = suggestion_router(SuggestionRouterState {
        service: Arc::new(h.service),
        authorization_state: MacroAuthorizationState::new(Arc::new(Owner)),
    });
    let response = app
        .oneshot(
            Request::put(format!("/suggestions/{}/draft", suggestion.id))
                .header("authorization", "Bearer owner")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "emailDraftId": Uuid::now_v7(),
                        "reason": "Drafted the reply",
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

/// The person's own session generates nothing, so it names no topics.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_person_themself_cannot_name_a_topic(pool: PgPool) {
    let h = harness(pool, true).await;
    h.session(OWNER, "suggestions").await;
    let app: Router = suggestion_router(SuggestionRouterState {
        service: Arc::new(h.service),
        authorization_state: MacroAuthorizationState::new(Arc::new(Owner)),
    });
    let response = app
        .oneshot(
            Request::put("/suggestions/topics")
                .header("authorization", "Bearer owner")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"key":"event:offsite","name":"Spring offsite"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}
