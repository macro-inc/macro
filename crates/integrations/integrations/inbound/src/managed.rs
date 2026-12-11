//! `/teammates/{account}/connectors`: the connections of an account the
//! caller manages, such as an agent teammate's, for its owner. The same
//! answers and changes as `/connectors`, made for the managed account: its
//! connections are its own, and the owner signs in to whichever vendor
//! account they choose on its behalf. Who manages whom is the host's to
//! say ([`ConnectorsRouterState::with_managed_accounts`]); this crate knows
//! no teammates. Only a person in the app manages: never an account
//! manager's credential, a scoped run's, or any program.

use crate::axum_router::{
    ConnectorsHttpError, ConnectorsRouterState, add_server_for, complete_connect_for, list_for,
    remove_for, start_connect_for, update_for,
};
use crate::dto::{
    AddServerRequest, ConnectErrorResponse, ConnectStepResponse, ConnectorResponse,
    ManagedConnectorPath, UpdateConnectorRequest,
};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use integrations_core::discovery::ConnectorCatalogService;
use integrations_core::models::{AddedBy, ConnectingFor, ConnectorsError, ServerUrl};
use integrations_core::service::ConnectionManagementService;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use model_error_response::ErrorResponse;
use std::pin::Pin;
use upstream_error::UpstreamErrorResponse;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::AccountHolderOrInternal,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternalAuthorization,
    macro_authorization_inbound::is_program_run,
};

#[cfg(test)]
mod test;

/// Whose connections a person manages besides their own.
///
/// Boxed futures rather than `async fn`: the router state holds it as
/// `Arc<dyn ManagedAccounts>`, so hosts plug in their own answer without the
/// router growing a type parameter. Its only failure is an outage, which the
/// routes report as one, so a plain report is the error.
pub trait ManagedAccounts: Send + Sync + 'static {
    /// Whether `manager` manages `account`'s connections. An error is an
    /// outage, never a refusal.
    fn manages<'a>(
        &'a self,
        manager: &'a MacroUserIdStr<'static>,
        account: &'a MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Result<bool, rootcause::Report>> + Send + 'a>>;

    /// Every account whose connections `manager` manages, for finishing a
    /// connect flow without knowing whose it is first. An error is an
    /// outage.
    fn managed_by<'a>(
        &'a self,
        manager: &'a MacroUserIdStr<'static>,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<Vec<MacroUserIdStr<'static>>, rootcause::Report>>
                + Send
                + 'a,
        >,
    >;

    /// Whether `account`'s connections are someone else's to manage, so it
    /// may not change them itself. An error is an outage.
    fn is_managed<'a>(
        &'a self,
        account: &'a MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Result<bool, rootcause::Report>> + Send + 'a>>;
}

/// The authenticated `/teammates/{account}/connectors` routes.
pub fn managed_connectors_router<S, C, Auth, Global>(
    state: ConnectorsRouterState<S, C, Auth>,
) -> Router<Global>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
    Global: Send + Sync,
{
    Router::new()
        .route(
            "/teammates/{account}/connectors",
            get(list_managed_connectors::<S, C, Auth>).post(add_managed_server::<S, C, Auth>),
        )
        .route(
            "/teammates/{account}/connectors/{kind}/{id}",
            axum::routing::patch(update_managed_connector::<S, C, Auth>)
                .delete(remove_managed_connector::<S, C, Auth>),
        )
        .route(
            "/teammates/{account}/connectors/{kind}/{id}/connect",
            post(start_managed_connect::<S, C, Auth>),
        )
        .route(
            "/teammates/{account}/connectors/{kind}/{id}/complete",
            post(complete_managed_connect::<S, C, Auth>),
        )
        .with_state(state)
}

/// The person managing: never an account manager's or a scoped run's
/// credential (the policy refuses those), nor any program's request.
fn person<'a>(
    authorization: &'a UserOrInternalAuthorization,
    headers: &HeaderMap,
) -> Result<&'a MacroUserIdStr<'static>, ConnectorsHttpError> {
    if is_program_run(authorization.user.attribution(), headers) {
        return Err(ConnectorsHttpError::NotAPerson);
    }
    Ok(&authorization.user.macro_user_id)
}

/// The account a path names, when the caller manages it. Anyone else's, or
/// a path that names no account, is answered as if it did not exist.
async fn managed_account<S, C, Auth>(
    state: &ConnectorsRouterState<S, C, Auth>,
    manager: &MacroUserIdStr<'static>,
    account: &str,
) -> Result<MacroUserIdStr<'static>, ConnectorsHttpError> {
    let account = MacroUserIdStr::parse_from_str(account)
        .map(CowLike::into_owned)
        .map_err(|_| ConnectorsHttpError::NotManaged)?;
    let Some(managed) = &state.managed else {
        return Err(ConnectorsHttpError::NotManaged);
    };
    let manages = managed
        .manages(manager, &account)
        .await
        .map_err(|error| ConnectorsHttpError::Service(ConnectorsError::Internal(error)))?;
    if !manages {
        return Err(ConnectorsHttpError::NotManaged);
    }
    tracing::Span::current().record("managed", true);

    Ok(account)
}

/// The account path alone.
#[derive(Clone, Debug, serde::Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Path)]
pub struct ManagedAccountPath {
    /// The managed account's Macro user id.
    account: String,
}

#[utoipa::path(
    get,
    path = "/teammates/{account}/connectors",
    tag = "connectors",
    operation_id = "list_managed_connectors",
    params(ManagedAccountPath),
    responses(
        (status = 200, body = Vec<ConnectorResponse>),
        (status = 401, body = String),
        (status = 403, body = ErrorResponse, description = "Not a person in the app"),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 503, body = UpstreamErrorResponse, description = "A provider the connections go through is down; try again in a few minutes"),
    )
)]
/// Every app and server a managed account holds.
#[tracing::instrument(skip_all, err, fields(managed = tracing::field::Empty))]
pub async fn list_managed_connectors<S, C, Auth>(
    State(state): State<ConnectorsRouterState<S, C, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Path(path): Path<ManagedAccountPath>,
) -> Result<Json<Vec<ConnectorResponse>>, ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    let manager = person(&authorization.authorization, &headers)?;
    let account = managed_account(&state, manager, &path.account).await?;
    list_for(&state, &account).await
}

#[utoipa::path(
    post,
    path = "/teammates/{account}/connectors",
    tag = "connectors",
    operation_id = "add_managed_connector_server",
    params(ManagedAccountPath),
    request_body = AddServerRequest,
    responses(
        (status = 201, body = ConnectorResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = String),
        (status = 403, body = ErrorResponse, description = "Not a person in the app"),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 503, body = UpstreamErrorResponse, description = "A provider the connections go through is down; try again in a few minutes"),
    )
)]
/// Add a server by URL to a managed account, enabled and not yet signed in
/// to. Only an `https` URL: the teammate's calls carry its credentials.
#[tracing::instrument(skip_all, err, fields(managed = tracing::field::Empty))]
pub async fn add_managed_server<S, C, Auth>(
    State(state): State<ConnectorsRouterState<S, C, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Path(path): Path<ManagedAccountPath>,
    Json(body): Json<AddServerRequest>,
) -> Result<(StatusCode, Json<ConnectorResponse>), ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    let manager = person(&authorization.authorization, &headers)?;
    let account = managed_account(&state, manager, &path.account).await?;
    let url = ServerUrl::parse(&body.url)
        .map_err(|error| ConnectorsHttpError::InvalidRequest(error.to_string()))?;
    if !url.as_str().starts_with("https://") {
        return Err(ConnectorsError::NotHttps(url).into());
    }
    // The person managing it added it, in settings.
    add_server_for(&state, &account, body, AddedBy::User).await
}

#[utoipa::path(
    post,
    path = "/teammates/{account}/connectors/{kind}/{id}/connect",
    tag = "connectors",
    operation_id = "start_managed_connector_connect",
    params(ManagedConnectorPath),
    responses(
        (status = 200, body = ConnectStepResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = String),
        (status = 403, body = ErrorResponse, description = "Not a person in the app"),
        (status = 404, body = ErrorResponse),
        (status = 409, body = ConnectErrorResponse, description = "The user must connect the app again (`reconnect_required`)"),
        (status = 502, body = ConnectErrorResponse, description = "The connection service refused how Macro asked to connect (`connect_misconfigured`)"),
        (status = 500, body = ErrorResponse),
        (status = 503, body = UpstreamErrorResponse, description = "A provider the connections go through is down; try again in a few minutes"),
    )
)]
/// Begin connecting an app, or signing in to a server, for a managed account.
#[tracing::instrument(skip_all, err, fields(managed = tracing::field::Empty))]
pub async fn start_managed_connect<S, C, Auth>(
    State(state): State<ConnectorsRouterState<S, C, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Path(path): Path<ManagedConnectorPath>,
) -> Result<Json<ConnectStepResponse>, ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    let manager = person(&authorization.authorization, &headers)?;
    let account = managed_account(&state, manager, &path.account).await?;
    start_connect_for(
        &state,
        &account,
        &path.connector(),
        ConnectingFor::ManagedAccount,
    )
    .await
}

#[utoipa::path(
    post,
    path = "/teammates/{account}/connectors/{kind}/{id}/complete",
    tag = "connectors",
    operation_id = "complete_managed_connector_connect",
    params(ManagedConnectorPath),
    responses(
        (status = 200, body = ConnectorResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = String),
        (status = 403, body = ErrorResponse, description = "Not a person in the app"),
        (status = 404, body = ErrorResponse, description = "Not connected yet; poll again while the connect page is open"),
        (status = 409, body = ConnectErrorResponse, description = "The user must connect the app again (`reconnect_required`)"),
        (status = 502, body = ConnectErrorResponse, description = "The connection service refused how Macro asked to connect (`connect_misconfigured`)"),
        (status = 500, body = ErrorResponse),
        (status = 503, body = UpstreamErrorResponse, description = "A provider the connections go through is down; try again in a few minutes"),
    )
)]
/// Record the connection just made for a managed account.
#[tracing::instrument(skip_all, err, fields(managed = tracing::field::Empty))]
pub async fn complete_managed_connect<S, C, Auth>(
    State(state): State<ConnectorsRouterState<S, C, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Path(path): Path<ManagedConnectorPath>,
) -> Result<Json<ConnectorResponse>, ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    let manager = person(&authorization.authorization, &headers)?;
    let account = managed_account(&state, manager, &path.account).await?;
    complete_connect_for(&state, &account, &path.connector()).await
}

#[utoipa::path(
    patch,
    path = "/teammates/{account}/connectors/{kind}/{id}",
    tag = "connectors",
    operation_id = "update_managed_connector",
    params(ManagedConnectorPath),
    request_body = UpdateConnectorRequest,
    responses(
        (status = 204),
        (status = 400, body = ErrorResponse),
        (status = 401, body = String),
        (status = 403, body = ErrorResponse, description = "Not a person in the app"),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 503, body = UpstreamErrorResponse, description = "A provider the connections go through is down; try again in a few minutes"),
    )
)]
/// Turn a managed account's connection on or off, or rename it.
#[tracing::instrument(skip_all, err, fields(managed = tracing::field::Empty))]
pub async fn update_managed_connector<S, C, Auth>(
    State(state): State<ConnectorsRouterState<S, C, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Path(path): Path<ManagedConnectorPath>,
    Json(body): Json<UpdateConnectorRequest>,
) -> Result<StatusCode, ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    let manager = person(&authorization.authorization, &headers)?;
    let account = managed_account(&state, manager, &path.account).await?;
    update_for(&state, &account, &path.connector(), body).await
}

#[utoipa::path(
    delete,
    path = "/teammates/{account}/connectors/{kind}/{id}",
    tag = "connectors",
    operation_id = "remove_managed_connector",
    params(ManagedConnectorPath),
    responses(
        (status = 200, body = crate::dto::RemovedResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = String),
        (status = 403, body = ErrorResponse, description = "Not a person in the app"),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 503, body = UpstreamErrorResponse, description = "A provider the connections go through is down; try again in a few minutes"),
    )
)]
/// Remove a managed account's connection, revoking it where its provider can.
#[tracing::instrument(skip_all, err, fields(managed = tracing::field::Empty))]
pub async fn remove_managed_connector<S, C, Auth>(
    State(state): State<ConnectorsRouterState<S, C, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Path(path): Path<ManagedConnectorPath>,
) -> Result<Json<crate::dto::RemovedResponse>, ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    let manager = person(&authorization.authorization, &headers)?;
    let account = managed_account(&state, manager, &path.account).await?;
    remove_for(&state, &account, &path.connector()).await
}
