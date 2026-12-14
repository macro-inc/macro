//! `/connectors`: what the web shows and changes about a user's connections.
//!
//! Every answer is the service's: which apps and servers a user holds, with
//! their status as the rules decide it. Nothing here says which source holds
//! a connection or picks how to connect one; the service answers with the
//! [`ConnectStep`](integrations_core::models::ConnectStep) to take.

use crate::dto::{
    AddServerRequest, CatalogPageResponse, CatalogParams, ConnectErrorCode, ConnectErrorResponse,
    ConnectStepResponse, ConnectorPath, ConnectorResponse, FinishConnectRequest, Importable,
    InvalidKey, PreviousAppResponse, RemovedResponse, UnknownProvider, UpdateConnectorRequest,
};
use crate::managed::ManagedAccounts;
use crate::outage::{AppOperation, app_outage_response};
use crate::{ConnectorHook, fire};
use axum::{
    Json, Router,
    extract::{FromRef, Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
};
use integrations_core::discovery::ConnectorCatalogService;
use integrations_core::models::{
    AddedBy, AgentAccount, ConnectingFor, ConnectorId, ConnectorKey, ConnectorsError, ServerUrl,
    is_agent_account,
};
use integrations_core::service::ConnectionManagementService;
use macro_user_id::cowlike::CowLike as _;
use macro_user_id::user_id::MacroUserIdStr;
use model_error_response::ErrorResponse;
use std::sync::Arc;
use upstream_error::UpstreamErrorResponse;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::NotAccountManager, macro_authorization_inbound::UserOrInternal,
    macro_authorization_inbound::require_internal,
};

#[cfg(test)]
mod test;

/// Reads the flags an import's rollout waits on for one user. Object-safe
/// (`#[async_trait]`) so the router state names no adapter.
#[async_trait::async_trait]
pub trait ImportFlags: Send + Sync + 'static {
    /// The user's flags, or `None` when they cannot be read: every flagged
    /// import then reads as off.
    async fn load(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Option<feature_flags_core::FlagSnapshot>;
}

#[async_trait::async_trait]
impl<F: feature_flags_core::FeatureFlags + 'static> ImportFlags for F {
    async fn load(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Option<feature_flags_core::FlagSnapshot> {
        feature_flags_core::FeatureFlags::load(self, user)
            .await
            .inspect_err(|error| {
                tracing::warn!(error = ?error, "could not read import rollout flags; flagged imports read as off");
            })
            .ok()
    }
}

/// What the `/connectors` routes run on.
pub struct ConnectorsRouterState<S, C, Auth> {
    connectors: Arc<S>,
    catalog: Arc<C>,
    authorization_state: MacroAuthorizationState<Auth>,
    importable: Arc<Importable>,
    import_flags: Option<Arc<dyn ImportFlags>>,
    on_connected: Option<ConnectorHook>,
    on_removed: Option<ConnectorHook>,
    pub(crate) managed: Option<Arc<dyn ManagedAccounts>>,
}

impl<S, C, Auth> Clone for ConnectorsRouterState<S, C, Auth> {
    fn clone(&self) -> Self {
        Self {
            connectors: self.connectors.clone(),
            catalog: self.catalog.clone(),
            authorization_state: self.authorization_state.clone(),
            importable: self.importable.clone(),
            import_flags: self.import_flags.clone(),
            on_connected: self.on_connected.clone(),
            on_removed: self.on_removed.clone(),
            managed: self.managed.clone(),
        }
    }
}

impl<S, C, Auth> FromRef<ConnectorsRouterState<S, C, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &ConnectorsRouterState<S, C, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

impl<S, C, Auth> ConnectorsRouterState<S, C, Auth> {
    /// What `user` can import from, reading their flags only when an import
    /// waits on one.
    async fn importable_for(&self, user: &MacroUserIdStr<'static>) -> Importable {
        let snapshot = match (&self.import_flags, self.importable.flags().next()) {
            (Some(flags), Some(_)) => flags.load(user).await,
            _ => None,
        };
        self.importable.for_user(|flag| {
            snapshot
                .as_ref()
                .is_some_and(|snapshot| snapshot.is_enabled(flag))
        })
    }
}

impl<S, C, Auth> ConnectorsRouterState<S, C, Auth>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    /// The routes over the connection services and the catalog. No app is
    /// importable until [`with_importable`](Self::with_importable).
    pub fn new(
        connectors: S,
        catalog: C,
        authorization_state: MacroAuthorizationState<Auth>,
    ) -> Self {
        Self {
            connectors: Arc::new(connectors),
            catalog: Arc::new(catalog),
            authorization_state,
            importable: Arc::new(Importable::new()),
            import_flags: None,
            on_connected: None,
            on_removed: None,
            managed: None,
        }
    }

    /// The apps Macro can import from, which each listed connector reports
    /// as `importAvailable` when its connection provides what the import
    /// reads.
    pub fn with_importable(mut self, importable: Importable) -> Self {
        self.importable = Arc::new(importable);
        self
    }

    /// Read the flags of flagged imports
    /// ([`Importable::with_flagged`]) through `flags`. Without it a flagged
    /// import is off for everyone.
    pub fn with_import_flags(mut self, flags: Arc<dyn ImportFlags>) -> Self {
        self.import_flags = Some(flags);
        self
    }

    /// Run `hook` when a user finishes connecting an app.
    pub fn with_connected_hook(mut self, hook: ConnectorHook) -> Self {
        self.on_connected = Some(hook);
        self
    }

    /// Say whose connections someone else manages (an agent teammate's, by
    /// its owner): such an account cannot change its own connections here,
    /// only its manager can, through
    /// [`managed_connectors_router`](crate::managed::managed_connectors_router).
    pub fn with_managed_accounts(mut self, managed: Arc<dyn ManagedAccounts>) -> Self {
        self.managed = Some(managed);
        self
    }

    /// Run `hook` when a user removes a connection.
    pub fn with_removed_hook(mut self, hook: ConnectorHook) -> Self {
        self.on_removed = Some(hook);
        self
    }
}

/// The authenticated `/connectors` routes.
pub fn connectors_router<S, C, Auth, Global>(
    state: ConnectorsRouterState<S, C, Auth>,
) -> Router<Global>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
    Global: Send + Sync,
{
    let auth = state.authorization_state.clone();
    Router::new()
        .route(
            "/connectors",
            get(list_connectors::<S, C, Auth>).post(add_server::<S, C, Auth>),
        )
        .route("/connectors/catalog", get(browse_catalog::<S, C, Auth>))
        .route(
            "/connectors/previous",
            get(list_previous_apps::<S, C, Auth>).delete(forget_previous_apps::<S, C, Auth>),
        )
        .route(
            "/connectors/{kind}/{id}",
            axum::routing::patch(update_connector::<S, C, Auth>)
                .delete(remove_connector::<S, C, Auth>),
        )
        .route(
            "/connectors/{kind}/{id}/connect",
            post(start_connect::<S, C, Auth>),
        )
        .route(
            "/connectors/{kind}/{id}/complete",
            post(complete_connect::<S, C, Auth>),
        )
        .route(
            "/connectors/callback",
            post(finish_connector_callback::<S, C, Auth>),
        )
        // Only our services close an account's connections.
        .route(
            "/internal/connectors/user/{user}",
            axum::routing::delete(remove_account_connectors::<S, C, Auth>)
                .layer(require_internal(auth)),
        )
        .with_state(state)
}

/// Why a `/connectors` request failed.
#[derive(Debug, thiserror::Error)]
pub enum ConnectorsHttpError {
    /// The path names no app or server.
    #[error("invalid connector key: {0}")]
    InvalidKey(#[from] InvalidKey),
    /// The request is malformed.
    #[error("{0}")]
    InvalidRequest(String),
    /// The account is not an agent teammate's, so it is not closed this way.
    #[error("not an agent teammate's account")]
    NotAnAgent,
    /// The service refused or failed.
    #[error(transparent)]
    Service(#[from] ConnectorsError),
    /// The service refused or failed while working on `app`: a provider
    /// outage is answered naming the app.
    #[error("{error}")]
    ForApp {
        /// The service's error.
        error: ConnectorsError,
        /// The app the route was working on.
        app: ConnectorId,
        /// What it was doing to the app.
        operation: AppOperation,
    },
    /// The path names an account the caller does not manage, or none.
    #[error("no such account")]
    NotManaged,
    /// Someone else manages this account's connections.
    #[error("this account's connections are managed by its owner")]
    ManagedElsewhere,
    /// Only a person in the app manages someone else's connections.
    #[error("only a person in Macro can manage this account's connections")]
    NotAPerson,
}

impl From<UnknownProvider> for ConnectorsHttpError {
    fn from(unknown: UnknownProvider) -> Self {
        Self::Service(ConnectorsError::Internal(
            rootcause::Report::new(unknown).into_dynamic(),
        ))
    }
}

impl ConnectorsHttpError {
    /// The service's `error` while doing `operation` to `key`: an app's
    /// outage names the app; a server's keeps the general answer.
    pub(crate) fn about(
        key: &ConnectorKey,
        operation: AppOperation,
    ) -> impl FnOnce(ConnectorsError) -> Self + '_ {
        move |error| match key {
            ConnectorKey::App(app) => Self::ForApp {
                error,
                app: app.clone(),
                operation,
            },
            ConnectorKey::Server(_) => Self::Service(error),
        }
    }

    /// The code a client branches on when a connect fails for a reason it can
    /// explain to the user.
    fn connect_code(&self) -> Option<ConnectErrorCode> {
        match self {
            Self::Service(ConnectorsError::ConnectMisconfigured(_)) => {
                Some(ConnectErrorCode::ConnectMisconfigured)
            }
            Self::Service(ConnectorsError::RefusedConnect(_) | ConnectorsError::NeedsReauth(_)) => {
                Some(ConnectErrorCode::ReconnectRequired)
            }
            Self::Service(ConnectorsError::OAuthNotSupported) => {
                Some(ConnectErrorCode::OAuthNotSupported)
            }
            _ => None,
        }
    }
}

impl IntoResponse for ConnectorsHttpError {
    fn into_response(self) -> axum::response::Response {
        let this = match self {
            Self::ForApp {
                error: ConnectorsError::Upstream { error, .. },
                app,
                operation,
            } => return app_outage_response(error, &app, operation),
            Self::ForApp { error, .. } => Self::Service(error),
            other => other,
        };
        let status = match &this {
            Self::InvalidKey(_) | Self::InvalidRequest(_) => StatusCode::BAD_REQUEST,
            Self::NotAnAgent | Self::NotManaged => StatusCode::NOT_FOUND,
            Self::ManagedElsewhere | Self::NotAPerson => StatusCode::FORBIDDEN,
            // Folded into `Service` above.
            Self::ForApp { .. } => StatusCode::INTERNAL_SERVER_ERROR,
            Self::Service(error) => match error {
                ConnectorsError::UnknownApp(_)
                | ConnectorsError::NotFound(_)
                | ConnectorsError::UnknownConnect => StatusCode::NOT_FOUND,
                ConnectorsError::NeedsReauth(_) | ConnectorsError::SignedInAccountOnly(_) => {
                    StatusCode::CONFLICT
                }
                ConnectorsError::NonPublicServer(_)
                | ConnectorsError::NotHttps(_)
                | ConnectorsError::EmptyName
                | ConnectorsError::InvalidServerAuth(_)
                | ConnectorsError::OAuthNotSupported
                | ConnectorsError::RefusedConnect(_) => StatusCode::BAD_REQUEST,
                ConnectorsError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
                // A provider's outage answers 503 with a message the client
                // can show and a code it can branch on; the report stays in
                // the trace.
                ConnectorsError::Upstream { error, .. } => return error.into_response(),
                // The connection service is up but refused Macro's request.
                ConnectorsError::ConnectMisconfigured(_) => StatusCode::BAD_GATEWAY,
            },
        };
        // A connect that failed for a reason the client can explain: a
        // fixed message, since the report can quote the connection service.
        if let Some(code) = this.connect_code() {
            let message = match code {
                ConnectErrorCode::ConnectMisconfigured => "the app can't be connected right now",
                ConnectErrorCode::ReconnectRequired => "the app must be connected again",
                ConnectErrorCode::OAuthNotSupported => {
                    "this server does not support OAuth sign-in; configure an API key instead"
                }
            };
            return (
                status,
                Json(ConnectErrorResponse {
                    message: message.to_owned(),
                    code,
                }),
            )
                .into_response();
        }
        // An internal report can carry a vendor's answer or a stored URL;
        // the caller gets a plain message and the report stays in the trace.
        let message = match &this {
            Self::Service(ConnectorsError::Internal(_)) => {
                "the connectors service failed".to_owned()
            }
            other => other.to_string(),
        };

        (
            status,
            Json(ErrorResponse {
                message: message.into(),
            }),
        )
            .into_response()
    }
}

#[utoipa::path(
    get,
    path = "/connectors",
    tag = "connectors",
    operation_id = "list_connectors",
    responses(
        (status = 200, body = Vec<ConnectorResponse>),
        (status = 401, body = String),
        (status = 500, body = ErrorResponse),
        (status = 503, body = UpstreamErrorResponse, description = "A provider the connections go through is down; try again in a few minutes"),
    )
)]
/// Every app and server the user holds, with where they stand with it. A
/// connection that no longer counts shows as `notConnected`.
#[tracing::instrument(skip_all, err)]
pub async fn list_connectors<S, C, Auth>(
    State(state): State<ConnectorsRouterState<S, C, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, UserOrInternal>,
) -> Result<Json<Vec<ConnectorResponse>>, ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    list_for(&state, &authorization.authorization.user.macro_user_id).await
}

/// Refuse a change to `user`'s own connections when someone else manages
/// them. Only an agent teammate's account can be managed, so a person's
/// change never waits on, or fails with, the directory of managed accounts.
async fn refuse_managed<S, C, Auth>(
    state: &ConnectorsRouterState<S, C, Auth>,
    user: &MacroUserIdStr<'static>,
) -> Result<(), ConnectorsHttpError> {
    let Some(managed) = &state.managed else {
        return Ok(());
    };
    if !is_agent_account(user) {
        return Ok(());
    }
    let is_managed = managed
        .is_managed(user)
        .await
        .map_err(|error| ConnectorsHttpError::Service(ConnectorsError::Internal(error)))?;
    if is_managed {
        return Err(ConnectorsHttpError::ManagedElsewhere);
    }
    Ok(())
}

/// [`list_connectors`] for `user`.
pub(crate) async fn list_for<S, C, Auth>(
    state: &ConnectorsRouterState<S, C, Auth>,
    user: &MacroUserIdStr<'static>,
) -> Result<Json<Vec<ConnectorResponse>>, ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
{
    let (connectors, importable) =
        futures::join!(state.connectors.list(user), state.importable_for(user));

    Ok(Json(
        connectors?
            .iter()
            .map(|connector| ConnectorResponse::new(connector, &importable))
            .collect::<Result<_, _>>()?,
    ))
}

#[utoipa::path(
    get,
    path = "/connectors/previous",
    tag = "connectors",
    operation_id = "list_previous_apps",
    responses(
        (status = 200, body = Vec<PreviousAppResponse>),
        (status = 401, body = String),
        (status = 500, body = ErrorResponse),
    )
)]
/// The apps the user connected through a setup Macro no longer runs and
/// has not connected again, by name. Those connections are listed nowhere
/// else; one the user has connected again is deleted here.
#[tracing::instrument(skip_all, err)]
pub async fn list_previous_apps<S, C, Auth>(
    State(state): State<ConnectorsRouterState<S, C, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, NotAccountManager<UserOrInternal>>,
) -> Result<Json<Vec<PreviousAppResponse>>, ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    let user = &authorization.authorization.user.macro_user_id;
    let apps = state.connectors.previous(user).await?;
    Ok(Json(
        apps.into_iter().map(PreviousAppResponse::from).collect(),
    ))
}

#[utoipa::path(
    delete,
    path = "/connectors/previous",
    tag = "connectors",
    operation_id = "forget_previous_apps",
    responses(
        (status = 204),
        (status = 401, body = String),
        (status = 500, body = ErrorResponse),
    )
)]
/// Stop listing the user's previous apps: their old connections are
/// deleted, revoking nothing.
#[tracing::instrument(skip_all, err)]
pub async fn forget_previous_apps<S, C, Auth>(
    State(state): State<ConnectorsRouterState<S, C, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, NotAccountManager<UserOrInternal>>,
) -> Result<StatusCode, ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    let user = &authorization.authorization.user.macro_user_id;
    state.connectors.forget_previous(user).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/connectors",
    tag = "connectors",
    operation_id = "add_connector_server",
    request_body = AddServerRequest,
    responses(
        (status = 201, body = ConnectorResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = String),
        (status = 403, body = ErrorResponse, description = "Someone else manages this account's connections"),
        (status = 500, body = ErrorResponse),
        (status = 503, body = UpstreamErrorResponse, description = "A provider the connections go through is down; try again in a few minutes"),
    )
)]
/// Add a server by URL, enabled and not yet signed in to. A URL the user
/// already has is answered as it stands. A server at an app's address is
/// that app.
#[tracing::instrument(skip_all, err)]
pub async fn add_server<S, C, Auth>(
    State(state): State<ConnectorsRouterState<S, C, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, NotAccountManager<UserOrInternal>>,
    Json(body): Json<AddServerRequest>,
) -> Result<(StatusCode, Json<ConnectorResponse>), ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    let user = &authorization.authorization.user.macro_user_id;
    refuse_managed(&state, user).await?;
    add_server_for(&state, user, body, AddedBy::User).await
}

/// [`add_server`] for `user`, added by `added_by`.
pub(crate) async fn add_server_for<S, C, Auth>(
    state: &ConnectorsRouterState<S, C, Auth>,
    user: &MacroUserIdStr<'static>,
    body: AddServerRequest,
    added_by: AddedBy,
) -> Result<(StatusCode, Json<ConnectorResponse>), ConnectorsHttpError>
where
    S: ConnectionManagementService,
{
    let url = ServerUrl::parse(&body.url)
        .map_err(|error| ConnectorsHttpError::InvalidRequest(error.to_string()))?;
    let static_auth = body
        .auth
        .map(|auth| auth.into_static_auth())
        .transpose()
        .map_err(ConnectorsError::from)?
        .flatten();
    let connector = state
        .connectors
        .add_server(user, url, &body.name, added_by, static_auth)
        .await?;

    Ok((
        StatusCode::CREATED,
        Json(ConnectorResponse::new(
            &connector,
            &state.importable_for(user).await,
        )?),
    ))
}

#[utoipa::path(
    get,
    path = "/connectors/catalog",
    tag = "connectors",
    operation_id = "browse_connector_catalog",
    params(CatalogParams),
    responses(
        (status = 200, body = CatalogPageResponse),
        (status = 401, body = String),
        (status = 500, body = ErrorResponse),
        (status = 503, body = UpstreamErrorResponse, description = "A provider the connections go through is down; try again in a few minutes"),
    )
)]
/// Browse or search the apps the user can connect, most popular first.
#[tracing::instrument(skip_all, err)]
pub async fn browse_catalog<S, C, Auth>(
    State(state): State<ConnectorsRouterState<S, C, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    Query(params): Query<CatalogParams>,
) -> Result<Json<CatalogPageResponse>, ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    let user = &authorization.authorization.user.macro_user_id;
    let page = state
        .catalog
        .search(
            user,
            params.search.as_deref(),
            params.cursor.as_deref(),
            params.limit,
        )
        .await?;

    Ok(Json(CatalogPageResponse {
        apps: page
            .apps
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<_, _>>()?,
        next_cursor: page.next_cursor,
        incomplete: page.incomplete,
    }))
}

#[utoipa::path(
    post,
    path = "/connectors/{kind}/{id}/connect",
    tag = "connectors",
    operation_id = "start_connector_connect",
    params(ConnectorPath),
    responses(
        (status = 200, body = ConnectStepResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = String),
        (status = 403, body = ErrorResponse, description = "Someone else manages this account's connections"),
        (status = 404, body = ErrorResponse),
        (status = 409, body = ConnectErrorResponse, description = "The user must connect the app again (`reconnect_required`)"),
        (status = 502, body = ConnectErrorResponse, description = "The connection service refused how Macro asked to connect (`connect_misconfigured`)"),
        (status = 500, body = ErrorResponse),
        (status = 503, body = UpstreamErrorResponse, description = "A provider the connections go through is down; try again in a few minutes"),
    )
)]
/// Begin connecting an app, or signing in to a server added by URL. Answers
/// the step the user takes next.
#[tracing::instrument(skip_all, err)]
pub async fn start_connect<S, C, Auth>(
    State(state): State<ConnectorsRouterState<S, C, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, NotAccountManager<UserOrInternal>>,
    Path(path): Path<ConnectorPath>,
) -> Result<Json<ConnectStepResponse>, ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    let user = &authorization.authorization.user.macro_user_id;
    refuse_managed(&state, user).await?;
    start_connect_for(&state, user, &path, ConnectingFor::Themselves).await
}

/// [`start_connect`] for `user`.
pub(crate) async fn start_connect_for<S, C, Auth>(
    state: &ConnectorsRouterState<S, C, Auth>,
    user: &MacroUserIdStr<'static>,
    path: &ConnectorPath,
    connecting: ConnectingFor,
) -> Result<Json<ConnectStepResponse>, ConnectorsHttpError>
where
    S: ConnectionManagementService,
{
    let key = path.connect_key()?;
    let step = state
        .connectors
        .start_connect(user, &key, connecting)
        .await
        .map_err(ConnectorsHttpError::about(&key, AppOperation::Connect))?;

    Ok(Json(step.into()))
}

#[utoipa::path(
    post,
    path = "/connectors/{kind}/{id}/complete",
    tag = "connectors",
    operation_id = "complete_connector_connect",
    params(ConnectorPath),
    responses(
        (status = 200, body = ConnectorResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = String),
        (status = 403, body = ErrorResponse, description = "Someone else manages this account's connections"),
        (status = 404, body = ErrorResponse, description = "Not connected yet; poll again while the connect page is open"),
        (status = 409, body = ConnectErrorResponse, description = "The user must connect the app again (`reconnect_required`)"),
        (status = 502, body = ConnectErrorResponse, description = "The connection service refused how Macro asked to connect (`connect_misconfigured`)"),
        (status = 500, body = ErrorResponse),
        (status = 503, body = UpstreamErrorResponse, description = "A provider the connections go through is down; try again in a few minutes"),
    )
)]
/// Record the connection the user just finished making, once the connect
/// page or dialog is done. Answers 404 until it exists, so it can be polled.
/// A server added by URL finishes on its OAuth callback; this answers it as
/// it stands.
#[tracing::instrument(skip_all, err)]
pub async fn complete_connect<S, C, Auth>(
    State(state): State<ConnectorsRouterState<S, C, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, NotAccountManager<UserOrInternal>>,
    Path(path): Path<ConnectorPath>,
) -> Result<Json<ConnectorResponse>, ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    let user = &authorization.authorization.user.macro_user_id;
    refuse_managed(&state, user).await?;
    complete_connect_for(&state, user, &path).await
}

/// [`complete_connect`] for `user`.
pub(crate) async fn complete_connect_for<S, C, Auth>(
    state: &ConnectorsRouterState<S, C, Auth>,
    user: &MacroUserIdStr<'static>,
    path: &ConnectorPath,
) -> Result<Json<ConnectorResponse>, ConnectorsHttpError>
where
    S: ConnectionManagementService,
{
    let key = path.connect_key()?;
    let connector = match &key {
        ConnectorKey::App(app) => {
            let connector = state
                .connectors
                .complete_connect(user, app)
                .await
                .map_err(ConnectorsHttpError::about(&key, AppOperation::Connect))?;
            fire(
                state.on_connected.as_ref(),
                user,
                std::slice::from_ref(connector.key()),
            )
            .await;
            connector
        }
        ConnectorKey::Server(_) => state
            .connectors
            .list(user)
            .await?
            .into_iter()
            .find(|connector| *connector.key() == key)
            .ok_or(ConnectorsError::NotFound(key))?,
    };

    Ok(Json(ConnectorResponse::new(
        &connector,
        &state.importable_for(user).await,
    )?))
}

#[utoipa::path(
    post,
    path = "/connectors/callback",
    tag = "connectors",
    operation_id = "finish_connector_callback",
    request_body = FinishConnectRequest,
    responses(
        (status = 200, body = ConnectorResponse),
        (status = 400, body = ErrorResponse, description = "The connect was refused or its redirect does not check out"),
        (status = 401, body = String),
        (status = 404, body = ErrorResponse, description = "No connect flow of the caller's has this state"),
        (status = 409, body = ConnectErrorResponse, description = "The user must connect the app again (`reconnect_required`)"),
        (status = 502, body = ConnectErrorResponse, description = "The connection service refused how Macro asked to connect (`connect_misconfigured`)"),
        (status = 500, body = ErrorResponse),
        (status = 503, body = UpstreamErrorResponse, description = "A provider the connections go through is down; try again in a few minutes"),
    )
)]
/// Finish a connect flow with the redirect the connector sent the browser
/// back with: the web app's callback page posts it as received. Only the
/// account the flow was started for, or the person managing it, finishes
/// it; anyone else's flow is answered as unknown.
#[tracing::instrument(skip_all, err, fields(managed = tracing::field::Empty))]
pub async fn finish_connector_callback<S, C, Auth>(
    State(state): State<ConnectorsRouterState<S, C, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, NotAccountManager<UserOrInternal>>,
    Json(body): Json<FinishConnectRequest>,
) -> Result<Json<ConnectorResponse>, ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    let caller = &authorization.authorization.user.macro_user_id;
    let may_finish = may_finish(&state, caller).await?;
    let finished = state
        .connectors
        .finish_connect(Some(&may_finish), &body.into())
        .await?;
    let account = finished.user();
    if account != caller {
        tracing::Span::current().record("managed", true);
    }
    let keys: Vec<ConnectorKey> = finished
        .connectors()
        .iter()
        .map(|connector| connector.key().clone())
        .collect();
    fire(state.on_connected.as_ref(), account, &keys).await;
    // A connect finishes one app or server; the first connector is the one
    // the user asked for, the rest (other apps the same connection is to)
    // ride along.
    let connector = finished
        .connectors()
        .first()
        .ok_or(ConnectorsError::UnknownConnect)?;
    Ok(Json(ConnectorResponse::new(
        connector,
        &state.importable_for(account).await,
    )?))
}

/// The accounts `caller` may finish a connect flow for: their own, unless
/// someone else manages it, and each account they manage.
async fn may_finish<S, C, Auth>(
    state: &ConnectorsRouterState<S, C, Auth>,
    caller: &MacroUserIdStr<'static>,
) -> Result<Vec<MacroUserIdStr<'static>>, ConnectorsHttpError> {
    let own = match refuse_managed(state, caller).await {
        Ok(()) => Some(caller.clone()),
        Err(ConnectorsHttpError::ManagedElsewhere) => None,
        Err(error) => return Err(error),
    };
    let managed = match &state.managed {
        Some(managed) => managed
            .managed_by(caller)
            .await
            .map_err(|error| ConnectorsHttpError::Service(ConnectorsError::Internal(error)))?,
        None => Vec::new(),
    };
    Ok(own.into_iter().chain(managed).collect())
}

#[utoipa::path(
    patch,
    path = "/connectors/{kind}/{id}",
    tag = "connectors",
    operation_id = "update_connector",
    params(ConnectorPath),
    request_body = UpdateConnectorRequest,
    responses(
        (status = 204),
        (status = 400, body = ErrorResponse),
        (status = 401, body = String),
        (status = 403, body = ErrorResponse, description = "Someone else manages this account's connections"),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 503, body = UpstreamErrorResponse, description = "A provider the connections go through is down; try again in a few minutes"),
    )
)]
/// Turn a connection on or off, or rename it.
#[tracing::instrument(skip_all, err)]
pub async fn update_connector<S, C, Auth>(
    State(state): State<ConnectorsRouterState<S, C, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, NotAccountManager<UserOrInternal>>,
    Path(path): Path<ConnectorPath>,
    Json(body): Json<UpdateConnectorRequest>,
) -> Result<StatusCode, ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    let user = &authorization.authorization.user.macro_user_id;
    refuse_managed(&state, user).await?;
    update_for(&state, user, &path, body).await
}

/// [`update_connector`] for `user`.
pub(crate) async fn update_for<S, C, Auth>(
    state: &ConnectorsRouterState<S, C, Auth>,
    user: &MacroUserIdStr<'static>,
    path: &ConnectorPath,
    body: UpdateConnectorRequest,
) -> Result<StatusCode, ConnectorsHttpError>
where
    S: ConnectionManagementService,
{
    let key = path.key()?;
    if body.enabled.is_none() && body.name.is_none() && body.auth.is_none() {
        return Err(ConnectorsHttpError::InvalidRequest(
            "set at least one of `enabled`, `name`, or `auth`".to_owned(),
        ));
    }

    let static_auth = body
        .auth
        .map(|auth| auth.into_static_auth())
        .transpose()
        .map_err(ConnectorsError::from)?;
    if body.name.as_deref().is_some_and(|n| n.trim().is_empty()) {
        return Err(ConnectorsError::EmptyName.into());
    }

    if let Some(auth) = static_auth {
        state
            .connectors
            .set_static_auth(user, &key, auth)
            .await
            .map_err(ConnectorsHttpError::about(&key, AppOperation::Update))?;
    }
    if let Some(name) = &body.name {
        state
            .connectors
            .rename(user, &key, name)
            .await
            .map_err(ConnectorsHttpError::about(&key, AppOperation::Update))?;
    }
    if let Some(enabled) = body.enabled {
        state
            .connectors
            .set_enabled(user, &key, enabled)
            .await
            .map_err(ConnectorsHttpError::about(&key, AppOperation::Update))?;
    }

    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete,
    path = "/connectors/{kind}/{id}",
    tag = "connectors",
    operation_id = "remove_connector",
    params(ConnectorPath),
    responses(
        (status = 200, body = RemovedResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = String),
        (status = 403, body = ErrorResponse, description = "Someone else manages this account's connections"),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 503, body = UpstreamErrorResponse, description = "A provider the connections go through is down; try again in a few minutes"),
    )
)]
/// Remove a connection, revoking it where its provider can. Removing GitHub
/// unlinks the account.
#[tracing::instrument(skip_all, err)]
pub async fn remove_connector<S, C, Auth>(
    State(state): State<ConnectorsRouterState<S, C, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    Path(path): Path<ConnectorPath>,
) -> Result<Json<RemovedResponse>, ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    let user = &authorization.authorization.user.macro_user_id;
    refuse_managed(&state, user).await?;
    remove_for(&state, user, &path).await
}

/// [`remove_connector`] for `user`.
pub(crate) async fn remove_for<S, C, Auth>(
    state: &ConnectorsRouterState<S, C, Auth>,
    user: &MacroUserIdStr<'static>,
    path: &ConnectorPath,
) -> Result<Json<RemovedResponse>, ConnectorsHttpError>
where
    S: ConnectionManagementService,
{
    let key = path.key()?;
    let revocation = state
        .connectors
        .remove(user, &key)
        .await
        .map_err(ConnectorsHttpError::about(&key, AppOperation::Remove))?;
    fire(state.on_removed.as_ref(), user, std::slice::from_ref(&key)).await;

    Ok(Json(RemovedResponse {
        vendor_revoke: revocation.map(Into::into),
    }))
}

/// Remove every connection an agent teammate's account holds, revoking each
/// where its provider can; the account holding none is answered the same.
/// For the service removing the teammate: internal callers only, and a
/// person's account is not found. Each connection that went is announced as
/// removed; one that would not go then fails the call, so calling again
/// finishes the job.
#[tracing::instrument(skip_all, err)]
pub async fn remove_account_connectors<S, C, Auth>(
    State(state): State<ConnectorsRouterState<S, C, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path(user): Path<String>,
) -> Result<StatusCode, ConnectorsHttpError>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
    Auth: MacroAuthorizationService,
{
    let user = MacroUserIdStr::parse_from_str(&user)
        .map_err(|_| ConnectorsHttpError::InvalidRequest("not a user id".to_owned()))?
        .into_owned();
    let account = AgentAccount::new(user).ok_or(ConnectorsHttpError::NotAnAgent)?;
    let closed = state.connectors.remove_all(&account).await;
    fire(state.on_removed.as_ref(), account.user(), &closed.removed).await;

    closed
        .failure
        .map_or(Ok(StatusCode::NO_CONTENT), |error| Err(error.into()))
}
