//! The runtime's routes under `/artifacts`: a page's credential, the
//! viewer's consent, and rail pins.
//!
//! Each is for a person in Macro's own app. A scoped credential (an agent
//! run's or an artifact page's), an account manager's, a bot, an internal
//! caller and any program are refused, so a page can never get a credential,
//! grant itself consent or pin itself.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::extract::{FromRef, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use entity_access::domain::ports::EntityAccessService;
use entity_access::inbound::axum_extractors::DocumentAccessExtractor;
use macro_authorization::{
    AccountHolderOrInternal, MacroAuthorizationExtractor, MacroAuthorizationService,
    MacroAuthorizationState, MacroUserAuthentication, UserOrInternalCaller, is_program_run,
};
use model_error_response::ErrorResponse;
use models_permissions::share_permission::access_level::ViewAccessLevel;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::domain::error::ArtifactError;
use crate::domain::runtime_api::ArtifactRuntimeApi;
use crate::domain::runtime_models::{
    CredentialScope, PageCredential, RailPin, ViewerConsent, ViewerLevel,
};
use crate::inbound::axum_router::{ArtifactDocumentContext, load_artifact_document};

/// State for the runtime routes.
pub struct RuntimeRouterState<R, D, Svc, Auth> {
    /// The runtime's use cases.
    pub runtime: Arc<R>,
    /// Loads the document a route names.
    pub documents: Arc<D>,
    /// Entity access, for receipts.
    pub access_service: Arc<Svc>,
    /// Request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<R, D, Svc, Auth> Clone for RuntimeRouterState<R, D, Svc, Auth> {
    fn clone(&self) -> Self {
        Self {
            runtime: Arc::clone(&self.runtime),
            documents: Arc::clone(&self.documents),
            access_service: Arc::clone(&self.access_service),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<R, D, Svc, Auth> FromRef<RuntimeRouterState<R, D, Svc, Auth>> for Arc<Svc> {
    fn from_ref(state: &RuntimeRouterState<R, D, Svc, Auth>) -> Self {
        Arc::clone(&state.access_service)
    }
}

impl<R, D, Svc, Auth> FromRef<RuntimeRouterState<R, D, Svc, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &RuntimeRouterState<R, D, Svc, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// The person in Macro's app making the request: never an internal caller
/// or a program.
fn person_in_app<Auth>(
    caller: &MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: &HeaderMap,
) -> Result<MacroUserAuthentication, ArtifactError> {
    let authorization = &caller.authorization;
    if authorization.caller != UserOrInternalCaller::User
        || is_program_run(authorization.user.attribution(), headers)
    {
        return Err(ArtifactError::PersonOnly);
    }
    Ok(authorization.user.clone())
}

/// A viewer's consent to a page acting as them.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactConsentResponse {
    /// When they agreed.
    pub granted_at: DateTime<Utc>,
    /// The connected apps they let the page use as them, by slug.
    pub apps: Vec<String>,
}

impl From<ViewerConsent> for ArtifactConsentResponse {
    fn from(consent: ViewerConsent) -> Self {
        Self {
            granted_at: consent.granted_at,
            apps: consent.apps.into_iter().collect(),
        }
    }
}

/// `POST /artifacts/{document_id}/consent`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GrantArtifactConsentRequest {
    /// The connected apps the person lets the page use as them, by slug:
    /// those the page's version names, as Macro's dialog showed them. Added
    /// to any they allowed before.
    pub apps: BTreeSet<String>,
}

/// `GET /artifacts/{document_id}/consent`.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactConsentStateResponse {
    /// The caller's live consent, or `null` when they have not given one or
    /// withdrew it.
    pub consent: Option<ArtifactConsentResponse>,
}

/// What Macro's frame holds to run the caller's requests from a page. The
/// token is for the frame only: it is never given to the page.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactCredentialResponse {
    /// A Macro API token for the caller that signs the artifact and `scope`.
    pub token: String,
    /// When it stops being accepted; the frame renews it before then.
    pub expires_at: DateTime<Utc>,
    /// The scope it signs.
    pub scope: CredentialScope,
    /// The caller's level on the artifact.
    pub level: ViewerLevel,
    /// The caller's live consent, or `null`.
    pub consent: Option<ArtifactConsentResponse>,
}

impl std::fmt::Debug for ArtifactCredentialResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ArtifactCredentialResponse")
            .field("token", &"[redacted]")
            .field("expires_at", &self.expires_at)
            .field("scope", &self.scope)
            .field("level", &self.level)
            .finish()
    }
}

impl From<PageCredential> for ArtifactCredentialResponse {
    fn from(page: PageCredential) -> Self {
        Self {
            token: page.credential.token,
            expires_at: page.credential.expires_at,
            scope: page.scope,
            level: page.level,
            consent: page.consent.map(Into::into),
        }
    }
}

/// An artifact on the caller's rail.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactRailPinResponse {
    /// The artifact document.
    pub document_id: String,
    /// Its name.
    pub name: String,
    /// When it was pinned.
    pub pinned_at: DateTime<Utc>,
}

impl From<RailPin> for ArtifactRailPinResponse {
    fn from(pin: RailPin) -> Self {
        Self {
            document_id: pin.document_id,
            name: pin.name,
            pinned_at: pin.pinned_at,
        }
    }
}

/// `GET /artifacts/pins`.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactRailPinsResponse {
    /// Oldest first; only artifacts the caller can still open.
    pub pins: Vec<ArtifactRailPinResponse>,
}

/// A short-lived credential for Macro's frame to run the caller's requests
/// from the artifact's page, scoped by the caller's level: reads only at
/// "Can view", changes too from "Can use" up. Rate-limited per artifact and
/// viewer.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/credential",
    operation_id = "issue_artifact_page_credential",
    params(("document_id" = String, Path, description = "The artifact document")),
    responses(
        (status = 200, body = ArtifactCredentialResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 429, description = "Too many credentials for this artifact and viewer", body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn credential_handler<R, D, Svc, Auth>(
    State(state): State<RuntimeRouterState<R, D, Svc, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
) -> Result<Json<ArtifactCredentialResponse>, ArtifactError>
where
    R: ArtifactRuntimeApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    person_in_app(&caller, &headers)?;
    let credential = state
        .runtime
        .credential(&access.entity_access_receipt)
        .await?;
    Ok(Json(credential.into()))
}

/// The caller's consent to the page acting as them.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/{document_id}/consent",
    operation_id = "get_artifact_consent",
    params(("document_id" = String, Path, description = "The artifact document")),
    responses(
        (status = 200, body = ArtifactConsentStateResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn get_consent_handler<R, D, Svc, Auth>(
    State(state): State<RuntimeRouterState<R, D, Svc, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
) -> Result<Json<ArtifactConsentStateResponse>, ArtifactError>
where
    R: ArtifactRuntimeApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    person_in_app(&caller, &headers)?;
    let consent = state.runtime.consent(&access.entity_access_receipt).await?;
    Ok(Json(ArtifactConsentStateResponse {
        consent: consent.map(Into::into),
    }))
}

/// Let the page act as the caller in Macro, and use the connected apps the
/// request names. Asked once per artifact, again for an app a new version
/// adds, and again after someone other than the caller or the publisher they
/// agreed to publishes a version. Granting again keeps a consent that still
/// applies and adds its apps.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/consent",
    operation_id = "grant_artifact_consent",
    params(("document_id" = String, Path, description = "The artifact document")),
    request_body = GrantArtifactConsentRequest,
    responses(
        (status = 400, body = ErrorResponse),
        (status = 200, body = ArtifactConsentResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn grant_consent_handler<R, D, Svc, Auth>(
    State(state): State<RuntimeRouterState<R, D, Svc, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
    Json(request): Json<GrantArtifactConsentRequest>,
) -> Result<Json<ArtifactConsentResponse>, ArtifactError>
where
    R: ArtifactRuntimeApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    person_in_app(&caller, &headers)?;
    let consent = state
        .runtime
        .grant_consent(&access.entity_access_receipt, request.apps, Utc::now())
        .await?;
    Ok(Json(consent.into()))
}

/// Withdraw the caller's consent. The page keeps showing its own data and
/// shared reads.
#[utoipa::path(
    tag = "artifacts",
    delete,
    path = "/artifacts/{document_id}/consent",
    operation_id = "revoke_artifact_consent",
    params(("document_id" = String, Path, description = "The artifact document")),
    responses(
        (status = 204),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn revoke_consent_handler<R, D, Svc, Auth>(
    State(state): State<RuntimeRouterState<R, D, Svc, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
) -> Result<StatusCode, ArtifactError>
where
    R: ArtifactRuntimeApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    person_in_app(&caller, &headers)?;
    state
        .runtime
        .revoke_consent(&access.entity_access_receipt, Utc::now())
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The artifacts on the caller's rail that they can still open.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/pins",
    operation_id = "list_artifact_rail_pins",
    responses(
        (status = 200, body = ArtifactRailPinsResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn list_pins_handler<R, D, Svc, Auth>(
    State(state): State<RuntimeRouterState<R, D, Svc, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
) -> Result<Json<ArtifactRailPinsResponse>, ArtifactError>
where
    R: ArtifactRuntimeApi,
    Auth: MacroAuthorizationService,
{
    let user = person_in_app(&caller, &headers)?;
    let pins = state.runtime.pins(&user.macro_user_id).await?;
    Ok(Json(ArtifactRailPinsResponse {
        pins: pins.into_iter().map(Into::into).collect(),
    }))
}

/// Pin the artifact to the caller's rail. Anyone who can open it can pin it;
/// pinning it again changes nothing.
#[utoipa::path(
    tag = "artifacts",
    put,
    path = "/artifacts/{document_id}/pin",
    operation_id = "pin_artifact_to_rail",
    params(("document_id" = String, Path, description = "The artifact document")),
    responses(
        (status = 204),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, description = "The rail is full", body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn pin_handler<R, D, Svc, Auth>(
    State(state): State<RuntimeRouterState<R, D, Svc, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
) -> Result<StatusCode, ArtifactError>
where
    R: ArtifactRuntimeApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    person_in_app(&caller, &headers)?;
    state
        .runtime
        .pin(&access.entity_access_receipt, Utc::now())
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(serde::Deserialize)]
struct DocumentPath {
    document_id: String,
}

/// Remove the artifact from the caller's rail. Needs no access to it.
#[utoipa::path(
    tag = "artifacts",
    delete,
    path = "/artifacts/{document_id}/pin",
    operation_id = "unpin_artifact_from_rail",
    params(("document_id" = String, Path, description = "The artifact document")),
    responses(
        (status = 204),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn unpin_handler<R, D, Svc, Auth>(
    State(state): State<RuntimeRouterState<R, D, Svc, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    axum::extract::Path(path): axum::extract::Path<DocumentPath>,
) -> Result<StatusCode, ArtifactError>
where
    R: ArtifactRuntimeApi,
    Auth: MacroAuthorizationService,
{
    let user = person_in_app(&caller, &headers)?;
    state
        .runtime
        .unpin(&user.macro_user_id, &path.document_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The OpenAPI description of the runtime routes.
#[derive(utoipa::OpenApi)]
#[openapi(
    paths(
        credential_handler,
        get_consent_handler,
        grant_consent_handler,
        revoke_consent_handler,
        list_pins_handler,
        pin_handler,
        unpin_handler,
    ),
    components(schemas(
        ArtifactCredentialResponse,
        ArtifactConsentResponse,
        ArtifactConsentStateResponse,
        ArtifactRailPinResponse,
        ArtifactRailPinsResponse,
        CredentialScope,
        ViewerLevel,
    ))
)]
pub struct ArtifactsRuntimeApiDoc;

/// The runtime routes, to merge into the router nested at `/artifacts`.
pub fn runtime_router<R, D, Svc, Auth, S>(state: RuntimeRouterState<R, D, Svc, Auth>) -> Router<S>
where
    R: ArtifactRuntimeApi,
    D: ArtifactDocumentContext,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    S: Clone + Send + Sync + 'static,
{
    let document_routes = Router::new()
        .route(
            "/{document_id}/credential",
            post(credential_handler::<R, D, Svc, Auth>),
        )
        .route(
            "/{document_id}/consent",
            get(get_consent_handler::<R, D, Svc, Auth>)
                .post(grant_consent_handler::<R, D, Svc, Auth>)
                .delete(revoke_consent_handler::<R, D, Svc, Auth>),
        )
        .route(
            "/{document_id}/pin",
            put(pin_handler::<R, D, Svc, Auth>).delete(unpin_handler::<R, D, Svc, Auth>),
        )
        .route_layer(middleware::from_fn_with_state(
            Arc::clone(&state.documents),
            load_artifact_document::<D>,
        ));

    Router::new()
        .route("/pins", get(list_pins_handler::<R, D, Svc, Auth>))
        .merge(document_routes)
        .with_state(state)
}
