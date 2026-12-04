//! The runtime's routes under `/artifacts`: a page's credential, the
//! viewer's consent, rail pins and Home widgets.
//!
//! Each is for a person in Macro's own app. A scoped credential (an agent
//! run's or an artifact page's), an account manager's, a bot, an internal
//! caller and any program are refused, so a page can never get a credential,
//! grant itself consent, pin itself or put itself on someone's Home.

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
use serde_json::{Map, Value};
use utoipa::ToSchema;

use crate::domain::error::ArtifactError;
use crate::domain::runtime_api::ArtifactRuntimeApi;
use crate::domain::runtime_models::{
    CredentialScope, HomeWidget, PageCredential, RailPin, ViewerConsent, ViewerLevel,
    WidgetSettings,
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
}

impl From<ViewerConsent> for ArtifactConsentResponse {
    fn from(consent: ViewerConsent) -> Self {
        Self {
            granted_at: consent.granted_at,
        }
    }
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

/// What a Home widget shows: the settings a document embed keeps.
#[derive(Debug, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactHomeWidgetSettings {
    /// A scene id; `null` or absent is the main page.
    #[serde(default)]
    pub scene: Option<String>,
    /// Name to string, number or boolean, for the page's `macro.props`. The
    /// app passes the page only those its version declares, of their type.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub props: Map<String, Value>,
    /// The page's last measured height in pixels; `null` until measured.
    #[serde(default)]
    pub height: Option<u32>,
}

impl ArtifactHomeWidgetSettings {
    fn into_settings(self) -> Result<WidgetSettings, ArtifactError> {
        WidgetSettings::new(self.scene, self.props, self.height)
    }
}

/// An artifact on the caller's Home.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactHomeWidgetResponse {
    /// The artifact document.
    pub document_id: String,
    /// Its name.
    pub name: String,
    /// Its owner.
    pub owner_id: String,
    /// What it shows.
    pub settings: ArtifactHomeWidgetSettings,
    /// When it was added.
    pub added_at: DateTime<Utc>,
}

impl From<HomeWidget> for ArtifactHomeWidgetResponse {
    fn from(widget: HomeWidget) -> Self {
        Self {
            settings: ArtifactHomeWidgetSettings {
                scene: widget.settings.scene().map(str::to_owned),
                props: widget.settings.props().clone(),
                height: widget.settings.height(),
            },
            document_id: widget.document_id,
            name: widget.name,
            owner_id: widget.owner_id,
            added_at: widget.added_at,
        }
    }
}

/// `GET /artifacts/home-widgets`.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactHomeWidgetsResponse {
    /// In their order on Home; only artifacts the caller can still open.
    pub widgets: Vec<ArtifactHomeWidgetResponse>,
}

/// `PUT /artifacts/home-widgets/order`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactHomeWidgetOrderRequest {
    /// The caller's widgets in their new order; any not named follow.
    pub document_ids: Vec<String>,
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

/// Let the page act as the caller in Macro. Asked once per artifact, and
/// again after someone other than the caller or the publisher they agreed to
/// publishes a version. Granting again keeps a consent that still applies.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/consent",
    operation_id = "grant_artifact_consent",
    params(("document_id" = String, Path, description = "The artifact document")),
    responses(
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
) -> Result<Json<ArtifactConsentResponse>, ArtifactError>
where
    R: ArtifactRuntimeApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    person_in_app(&caller, &headers)?;
    let consent = state
        .runtime
        .grant_consent(&access.entity_access_receipt, Utc::now())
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

/// The artifacts on the caller's Home that they can still open, in order.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/home-widgets",
    operation_id = "list_artifact_home_widgets",
    responses(
        (status = 200, body = ArtifactHomeWidgetsResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn list_home_widgets_handler<R, D, Svc, Auth>(
    State(state): State<RuntimeRouterState<R, D, Svc, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
) -> Result<Json<ArtifactHomeWidgetsResponse>, ArtifactError>
where
    R: ArtifactRuntimeApi,
    Auth: MacroAuthorizationService,
{
    let user = person_in_app(&caller, &headers)?;
    let widgets = state.runtime.home_widgets(&user.macro_user_id).await?;
    Ok(Json(ArtifactHomeWidgetsResponse {
        widgets: widgets.into_iter().map(Into::into).collect(),
    }))
}

/// Add the artifact last on the caller's Home. Anyone who can open it can
/// add it, only for themselves; adding it again keeps it as it is.
#[utoipa::path(
    tag = "artifacts",
    put,
    path = "/artifacts/{document_id}/home-widget",
    operation_id = "add_artifact_home_widget",
    params(("document_id" = String, Path, description = "The artifact document")),
    request_body = ArtifactHomeWidgetSettings,
    responses(
        (status = 204),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, description = "Home shows as many artifacts as it holds", body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn add_home_widget_handler<R, D, Svc, Auth>(
    State(state): State<RuntimeRouterState<R, D, Svc, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
    Json(body): Json<ArtifactHomeWidgetSettings>,
) -> Result<StatusCode, ArtifactError>
where
    R: ArtifactRuntimeApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    person_in_app(&caller, &headers)?;
    state
        .runtime
        .add_home_widget(
            &access.entity_access_receipt,
            body.into_settings()?,
            Utc::now(),
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Replace the settings of the caller's widget of the artifact. Needs no
/// access to it: it is their own widget. 404 when it is not on their Home.
#[utoipa::path(
    tag = "artifacts",
    patch,
    path = "/artifacts/{document_id}/home-widget",
    operation_id = "update_artifact_home_widget",
    params(("document_id" = String, Path, description = "The artifact document")),
    request_body = ArtifactHomeWidgetSettings,
    responses(
        (status = 204),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn update_home_widget_handler<R, D, Svc, Auth>(
    State(state): State<RuntimeRouterState<R, D, Svc, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    axum::extract::Path(path): axum::extract::Path<DocumentPath>,
    Json(body): Json<ArtifactHomeWidgetSettings>,
) -> Result<StatusCode, ArtifactError>
where
    R: ArtifactRuntimeApi,
    Auth: MacroAuthorizationService,
{
    let user = person_in_app(&caller, &headers)?;
    state
        .runtime
        .update_home_widget(
            &user.macro_user_id,
            &path.document_id,
            body.into_settings()?,
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Remove the artifact from the caller's Home. Needs no access to it.
#[utoipa::path(
    tag = "artifacts",
    delete,
    path = "/artifacts/{document_id}/home-widget",
    operation_id = "remove_artifact_home_widget",
    params(("document_id" = String, Path, description = "The artifact document")),
    responses(
        (status = 204),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn remove_home_widget_handler<R, D, Svc, Auth>(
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
        .remove_home_widget(&user.macro_user_id, &path.document_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Put the caller's Home widgets in a new order.
#[utoipa::path(
    tag = "artifacts",
    put,
    path = "/artifacts/home-widgets/order",
    operation_id = "reorder_artifact_home_widgets",
    request_body = ArtifactHomeWidgetOrderRequest,
    responses(
        (status = 204),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn reorder_home_widgets_handler<R, D, Svc, Auth>(
    State(state): State<RuntimeRouterState<R, D, Svc, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Json(body): Json<ArtifactHomeWidgetOrderRequest>,
) -> Result<StatusCode, ArtifactError>
where
    R: ArtifactRuntimeApi,
    Auth: MacroAuthorizationService,
{
    let user = person_in_app(&caller, &headers)?;
    state
        .runtime
        .reorder_home_widgets(&user.macro_user_id, body.document_ids)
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
        list_home_widgets_handler,
        add_home_widget_handler,
        update_home_widget_handler,
        remove_home_widget_handler,
        reorder_home_widgets_handler,
    ),
    components(schemas(
        ArtifactCredentialResponse,
        ArtifactConsentResponse,
        ArtifactConsentStateResponse,
        ArtifactRailPinResponse,
        ArtifactRailPinsResponse,
        ArtifactHomeWidgetSettings,
        ArtifactHomeWidgetResponse,
        ArtifactHomeWidgetsResponse,
        ArtifactHomeWidgetOrderRequest,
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
        .route(
            "/{document_id}/home-widget",
            put(add_home_widget_handler::<R, D, Svc, Auth>)
                .patch(update_home_widget_handler::<R, D, Svc, Auth>)
                .delete(remove_home_widget_handler::<R, D, Svc, Auth>),
        )
        .route_layer(middleware::from_fn_with_state(
            Arc::clone(&state.documents),
            load_artifact_document::<D>,
        ));

    Router::new()
        .route("/pins", get(list_pins_handler::<R, D, Svc, Auth>))
        .route(
            "/home-widgets",
            get(list_home_widgets_handler::<R, D, Svc, Auth>),
        )
        .route(
            "/home-widgets/order",
            put(reorder_home_widgets_handler::<R, D, Svc, Auth>),
        )
        .merge(document_routes)
        .with_state(state)
}
