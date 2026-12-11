use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, header};
use axum::routing::{delete, get};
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

/// Every lookup fails.
#[derive(Clone)]
struct Unreadable;

impl DocumentKinds for Unreadable {
    type Err = std::io::Error;

    async fn class_of(&self, _document_id: &str) -> Result<Option<DocumentClass>, std::io::Error> {
        Err(std::io::Error::other("lookup failed"))
    }
}

/// DSS's shape behind the layer, each route answering 204: a document
/// (`/{document_id}`), a version of one (`/{document_id}/{document_version_id}`),
/// and a route naming no document (`/list`).
fn app<Kinds: DocumentKinds>(kinds: Kinds, policy: HandleTypePolicy) -> Router {
    let state = HandleCheckState::new(MacroAuthorizationState::new(Arc::new(Credentials)), kinds)
        .with_policy(policy);
    let ok = || async { axum::http::StatusCode::NO_CONTENT };
    let documents = Router::new()
        .route("/list", get(ok))
        .route("/{document_id}", delete(ok))
        .route("/{document_id}/{document_version_id}", get(ok))
        .layer(axum::middleware::from_fn_with_state(
            state,
            refuse_mismatched_handles::<Credentials, Kinds>,
        ));
    Router::new().nest("/documents", documents)
}

async fn send(
    app: Router,
    method: Method,
    path: &str,
    jwt: &str,
    receiver: Option<&str>,
) -> (u16, Option<Value>) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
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

async fn delete_through(
    app: Router,
    jwt: &str,
    receiver: Option<&str>,
    id: &str,
) -> (u16, Option<Value>) {
    send(
        app,
        Method::DELETE,
        &format!("/documents/{id}"),
        jwt,
        receiver,
    )
    .await
}

fn message(body: Option<Value>) -> String {
    body.unwrap()["message"].as_str().unwrap().to_owned()
}

/// `macro.documents.byId(taskId).delete()` in a gated run is refused,
/// naming `macro.tasks.byId`; the task's own handle goes through, and so
/// does a version read through it.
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
    assert!(message(body).contains("macro.tasks.byId(id)"));

    let task = format!("Task;id={TASK_ID}");
    let (status, _) = delete_through(app.clone(), GATED_JWT, Some(&task), TASK_ID).await;
    assert_eq!(status, 204);
    let (status, _) = send(
        app,
        Method::GET,
        &format!("/documents/{TASK_ID}/3"),
        GATED_JWT,
        Some(&task),
    )
    .await;
    assert_eq!(status, 204);
    assert_eq!(kinds.0.load(Ordering::SeqCst), 3);
}

/// A gated request on a document that names no document-family handle with
/// the path's id did not come through a handle: missing, unparseable,
/// another class, or another id is refused without a lookup.
#[tokio::test]
async fn a_gated_request_without_its_documents_handle_is_refused() {
    let kinds = Tasks::default();
    let app = app(kinds.clone(), HandleTypePolicy::RefuseMismatch);
    let task = format!("Task;id={TASK_ID}");
    for receiver in [
        None,
        Some(""),
        Some("Task;id=a/b"),
        Some("task;id=0b5a7c1e-task"),
        Some("Project;id=0b5a7c1e-task"),
        Some("Task;id=another-document"),
    ] {
        let (status, body) = delete_through(app.clone(), GATED_JWT, receiver, TASK_ID).await;
        assert_eq!(status, 403, "{receiver:?}");
        assert!(
            message(body).contains("only through its handle"),
            "{receiver:?}"
        );
    }
    // The handle names one document, the path another.
    let (status, _) = delete_through(app.clone(), GATED_JWT, Some(&task), "another-document").await;
    assert_eq!(status, 403);
    // A version route names its document too.
    let (status, _) = send(
        app.clone(),
        Method::GET,
        &format!("/documents/{TASK_ID}/3"),
        GATED_JWT,
        None,
    )
    .await;
    assert_eq!(status, 403);
    // A document id that isn't text can't be the handle's.
    let (status, _) = delete_through(app.clone(), GATED_JWT, Some(&task), "%FF").await;
    assert_eq!(status, 403);
    let (status, _) = delete_through(app, UNGATED_JWT, None, "%FF").await;
    assert_eq!(status, 204);
    assert_eq!(kinds.0.load(Ordering::SeqCst), 0);
}

/// Ungated requests, whatever they name, routes naming no document, and the
/// `Allow` switch pass without a lookup.
#[tokio::test]
async fn everything_else_passes_without_a_lookup() {
    let kinds = Tasks::default();
    let refuse = app(kinds.clone(), HandleTypePolicy::RefuseMismatch);
    let document = format!("Document;id={TASK_ID}");
    for receiver in [None, Some(document.as_str()), Some("Project;id=p")] {
        let (status, _) = delete_through(refuse.clone(), UNGATED_JWT, receiver, TASK_ID).await;
        assert_eq!(status, 204, "{receiver:?}");
    }
    for receiver in [None, Some(document.as_str())] {
        let (status, _) = send(
            refuse.clone(),
            Method::GET,
            "/documents/list",
            GATED_JWT,
            receiver,
        )
        .await;
        assert_eq!(status, 204, "{receiver:?}");
    }
    let allow = app(kinds.clone(), HandleTypePolicy::Allow);
    for receiver in [None, Some(document.as_str())] {
        let (status, _) = delete_through(allow.clone(), GATED_JWT, receiver, TASK_ID).await;
        assert_eq!(status, 204, "{receiver:?}");
    }
    assert_eq!(kinds.0.load(Ordering::SeqCst), 0);
}

/// An `Artifact` handle is a `Document` one: checked, and refused on a task.
#[tokio::test]
async fn an_artifact_handle_is_checked_as_a_document() {
    let kinds = Tasks::default();
    let (status, body) = delete_through(
        app(kinds.clone(), HandleTypePolicy::RefuseMismatch),
        GATED_JWT,
        Some(&format!("Artifact;id={TASK_ID}")),
        TASK_ID,
    )
    .await;
    assert_eq!(status, 403);
    assert!(message(body).contains("macro.tasks.byId(id)"));
    assert_eq!(kinds.0.load(Ordering::SeqCst), 1);
}

/// A lookup that fails refuses the request (503): the gate depends on it.
#[tokio::test]
async fn a_failed_lookup_fails_closed() {
    let (status, _) = delete_through(
        app(Unreadable, HandleTypePolicy::RefuseMismatch),
        GATED_JWT,
        Some(&format!("Task;id={TASK_ID}")),
        TASK_ID,
    )
    .await;
    assert_eq!(status, 503);
}
