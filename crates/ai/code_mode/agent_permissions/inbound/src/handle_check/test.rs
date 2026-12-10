use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, header};
use axum::routing::delete;
use http_body_util::BodyExt;
use macro_authorization_core::models::{
    InternalIdentityClaims, MacroAuthorizationError, ValidatedCredential,
};
use macro_authorization_inbound::SDK_RECEIVER_HEADER;
use model_user::UserContext;
use rootcause::Report;
use serde_json::Value;
use tower::ServiceExt;

use super::*;

const GATED_JWT: &str = "gated";
const UNGATED_JWT: &str = "ungated";
const TASK_ID: &str = "0b5a7c1e-task";

#[derive(Clone)]
struct Credentials;

fn context() -> UserContext {
    UserContext {
        user_id: "macro|handles@example.com".to_owned(),
        fusion_user_id: "f".to_owned(),
        permissions: None,
        organization_id: None,
    }
}

impl MacroAuthorizationService for Credentials {
    async fn authorize(&self, _jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        Ok(context())
    }

    async fn authorize_identity(
        &self,
        _jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        Ok(ValidatedCredential::session(context()))
    }

    async fn is_permission_gated(&self, jwt: &str) -> bool {
        jwt == GATED_JWT
    }

    async fn authorize_internal(
        &self,
        _provided_key: &str,
        _claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}

/// Every document is a task; counts lookups.
#[derive(Clone, Default)]
struct Tasks(Arc<AtomicUsize>);

impl DocumentKinds for Tasks {
    type Err = std::io::Error;

    async fn class_of(&self, _document_id: &str) -> Result<Option<DocumentClass>, std::io::Error> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(Some(DocumentClass::Task))
    }
}

/// `DELETE /documents/{id}` behind the layer, answering 204.
fn app(kinds: Tasks, policy: HandleTypePolicy) -> Router {
    let state = HandleCheckState::new(MacroAuthorizationState::new(Arc::new(Credentials)), kinds)
        .with_policy(policy);
    let documents = Router::new()
        .route(
            "/{document_id}",
            delete(|| async { axum::http::StatusCode::NO_CONTENT }),
        )
        .layer(axum::middleware::from_fn_with_state(
            state,
            refuse_mismatched_handles::<Credentials, Tasks>,
        ));
    Router::new().nest("/documents", documents)
}

async fn delete_through(
    app: Router,
    jwt: &str,
    receiver: Option<&str>,
    id: &str,
) -> (u16, Option<Value>) {
    let mut request = Request::builder()
        .method(Method::DELETE)
        .uri(format!("/documents/{id}"))
        .header(header::AUTHORIZATION, format!("Bearer {jwt}"));
    if let Some(receiver) = receiver {
        request = request.header(SDK_RECEIVER_HEADER, receiver);
    }
    let response = app
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status().as_u16();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).ok())
}

/// `macro.documents.byId(taskId).delete()` in a gated run is refused,
/// naming `macro.tasks.byId`; the task's own handle goes through.
#[tokio::test]
async fn a_gated_document_handle_on_a_task_is_refused() {
    let kinds = Tasks::default();
    let app = app(kinds.clone(), HandleTypePolicy::RefuseMismatch);
    let (status, body) = delete_through(
        app.clone(),
        GATED_JWT,
        Some(&format!("Document;id={TASK_ID}")),
        TASK_ID,
    )
    .await;
    assert_eq!(status, 403);
    let message = body.unwrap()["message"].as_str().unwrap().to_owned();
    assert!(message.contains("macro.tasks.byId(id)"), "{message}");

    let (status, _) =
        delete_through(app, GATED_JWT, Some(&format!("Task;id={TASK_ID}")), TASK_ID).await;
    assert_eq!(status, 204);
    assert_eq!(kinds.0.load(Ordering::SeqCst), 2);
}

/// Ungated runs, requests without a handle, handles of other classes or
/// other ids, and the `Allow` switch pass without a lookup.
#[tokio::test]
async fn everything_else_passes_without_a_lookup() {
    let kinds = Tasks::default();
    let refuse = app(kinds.clone(), HandleTypePolicy::RefuseMismatch);
    let document = format!("Document;id={TASK_ID}");
    for (jwt, receiver, id) in [
        (UNGATED_JWT, Some(document.as_str()), TASK_ID),
        (GATED_JWT, None, TASK_ID),
        (GATED_JWT, Some("Project;id=0b5a7c1e-task"), TASK_ID),
        (GATED_JWT, Some(document.as_str()), "another-document"),
        (GATED_JWT, Some("Document;id=a/b"), TASK_ID),
    ] {
        let (status, _) = delete_through(refuse.clone(), jwt, receiver, id).await;
        assert_eq!(status, 204, "{jwt} {receiver:?} {id}");
    }
    let (status, _) = delete_through(
        app(kinds.clone(), HandleTypePolicy::Allow),
        GATED_JWT,
        Some(&document),
        TASK_ID,
    )
    .await;
    assert_eq!(status, 204);
    assert_eq!(kinds.0.load(Ordering::SeqCst), 0);
}

#[test]
fn a_document_path_names_its_id() {
    assert_eq!(document_id("/abc"), Some("abc"));
    assert_eq!(document_id("/abc/permanent"), Some("abc"));
    assert_eq!(document_id("/documents/abc/text"), Some("abc"));
    assert_eq!(document_id("/"), None);
    assert_eq!(document_id(""), None);
}
