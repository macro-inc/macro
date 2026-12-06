//! The API's one router, composed from each context's.

use axum::{Json, Router, http::StatusCode, middleware, routing::get};
use connect_accounts::inbound::AccountsState;
use connect_admin::domain::operator::OperatorAuth;
use connect_api_connectors::domain::slack_home::SlackHomes;
use connect_api_connectors::inbound::ApiConnectorsState;
use connect_api_connectors::inbound::SlackHomeState;
use connect_api_connectors::outbound::{
    autodesk::AutodeskApi, google_drive::GoogleDriveApi, google_rest::GoogleApis,
    highlevel::HighLevelApi, slack::SlackApi,
};
use connect_connections::domain::oauth::OAuthService;
use connect_connections::domain::{ConnectionsService, Customers};
use connect_connections::inbound::ConnectionsState;
use connect_core::domain::ports::Grants;
use connect_gateway::inbound::GatewayState;
use connect_gateway::outbound::VendorMcp;
use connect_registry::App;
use connect_site::inbound::SiteState;
use connect_store::PostgresRepository;
use macro_tower_layers::{CustomOnFailure, CustomOnResponse, MakeSpanWithRemoteParent};
use std::sync::Arc;
use std::time::Duration;
use tower_http::{
    classify::{ServerErrorsAsFailures, SharedClassifier},
    trace::{DefaultOnBodyChunk, DefaultOnEos, TraceLayer},
};

/// Everything the API is built from: the composition root's one value.
pub struct Components {
    pub apps: &'static [App],
    pub accounts: Arc<dyn connect_accounts::domain::AccountRepository>,
    pub connections: Arc<ConnectionsService>,
    pub customers: Arc<dyn Customers>,
    pub operator: Arc<OperatorAuth>,
    pub oauth: Arc<OAuthService>,
    pub mcp_http: VendorMcp,
    pub google_drive: GoogleDriveApi,
    pub google_apis: GoogleApis,
    pub slack: SlackApi,
    pub autodesk: AutodeskApi,
    pub highlevel: HighLevelApi,
    pub admin: Option<Arc<connect_admin::inbound::Admin>>,
    /// Connect's outgoing mail: verification links for self-serve customers.
    pub mailer: Option<Arc<dyn connect_accounts::domain::Mailer>>,
    /// Signups allowed in 24 hours; `None` closes signup.
    pub signup_daily_limit: Option<u32>,
    /// Users' Slack App Homes, where the service runs with them.
    pub slack_homes: Option<SlackHomes>,
}

impl Components {
    /// Over one Postgres repository: real vendor clients; no admin, operator
    /// API, mailer or signup.
    pub fn new(
        apps: &'static [App],
        repository: Arc<PostgresRepository>,
        oauth: Arc<OAuthService>,
    ) -> Result<Self, rootcause::Report> {
        Ok(Self {
            apps,
            accounts: repository.clone(),
            connections: Arc::new(ConnectionsService::new(repository.clone())),
            customers: repository,
            operator: Arc::new(OperatorAuth::new(Vec::new(), None)),
            oauth,
            mcp_http: VendorMcp::new().map_err(rootcause::Report::new)?,
            google_drive: GoogleDriveApi::new().map_err(rootcause::Report::new)?,
            google_apis: GoogleApis::new().map_err(rootcause::Report::new)?,
            slack: SlackApi::new().map_err(rootcause::Report::new)?,
            autodesk: AutodeskApi::new().map_err(rootcause::Report::new)?,
            highlevel: HighLevelApi::new().map_err(rootcause::Report::new)?,
            admin: None,
            mailer: None,
            signup_daily_limit: None,
            slack_homes: None,
        })
    }
}

#[utoipa::path(get, path = "/health", responses((status = 200, description = "Service is ready")))]
pub(crate) async fn health() -> StatusCode {
    StatusCode::OK
}

async fn openapi_json() -> Json<utoipa::openapi::OpenApi> {
    Json(crate::openapi::openapi())
}
pub fn router(c: Components) -> Router {
    let grants: Arc<dyn Grants> = c.oauth.clone();
    let accounts = AccountsState {
        accounts: c.accounts,
        mailer: c.mailer,
        signup_daily_limit: c.signup_daily_limit,
        public_base: c.oauth.public_base().to_owned(),
    };
    let connections = ConnectionsState {
        apps: c.apps,
        connections: c.connections,
        oauth: c.oauth.clone(),
        customers: c.customers,
    };
    let api_connectors = Arc::new(ApiConnectorsState::new(
        c.google_drive,
        c.google_apis,
        c.slack,
        c.autodesk,
        c.highlevel,
        grants.clone(),
        c.slack_homes.clone(),
    ));
    let gateway = GatewayState {
        apps: c.apps,
        grants,
        mcp_http: c.mcp_http,
        api_connectors,
    };
    let site = SiteState {
        signup_open: accounts.signup_daily_limit.is_some(),
        public_base: accounts.public_base.clone(),
        catalog: connect_connections::inbound::catalog_entries(c.apps, &c.oauth).into(),
    };
    let slack_home = SlackHomeState {
        homes: c.slack_homes,
        disconnects: c.oauth.clone(),
    };

    // What reaches users' tools: a self-serve customer proves its email first.
    let gated = Router::new()
        .merge(connect_connections::inbound::gated_router(
            connections.clone(),
        ))
        .merge(connect_gateway::inbound::gateway_router(gateway))
        .route_layer(middleware::from_fn(
            connect_accounts::inbound::require_verified_email,
        ));
    let protected = Router::new()
        .merge(connect_connections::inbound::customer_router(
            connections.clone(),
        ))
        .merge(connect_accounts::inbound::customer_router(accounts.clone()))
        .merge(gated)
        // The last layer runs first: a request is authenticated, then metered.
        .route_layer(middleware::from_fn_with_state(
            accounts.clone(),
            connect_accounts::inbound::meter,
        ))
        .route_layer(middleware::from_fn_with_state(
            accounts.clone(),
            connect_accounts::inbound::customer_auth,
        ));
    let operator = Router::new()
        .merge(connect_accounts::inbound::operator_router(accounts.clone()))
        .merge(connect_connections::inbound::operator_router(
            connections.clone(),
        ))
        .route_layer(middleware::from_fn_with_state(
            c.operator,
            connect_admin::inbound::operator_auth,
        ));
    let routes = Router::new()
        .route("/health", get(health))
        .route("/openapi.json", get(openapi_json))
        .merge(connect_site::inbound::site_router(site))
        .merge(connect_connections::inbound::public_router(connections))
        .merge(connect_accounts::inbound::public_router(accounts))
        .merge(connect_api_connectors::inbound::slack_home_router(
            slack_home,
        ))
        .merge(protected)
        .merge(operator);
    let routes = match c.admin {
        Some(admin) => routes.merge(connect_admin::inbound::admin_router(admin)),
        None => routes,
    };
    routes
        .layer(middleware::from_fn(connect_site::inbound::security::layer))
        .layer(trace_layer())
}

/// A request this slow logs a warning: the gateway and OAuth callbacks wait
/// on vendors.
const SLOW_REQUEST: Duration = Duration::from_secs(5);

/// Request spans named by route, with credential and personal path params
/// redacted (macro_tower_layers), an adopted inbound `traceparent`, a warning
/// past `SLOW_REQUEST` and one error per 5xx. Not
/// `MacroRequestIdAndTracingLayer`: its `x-request-id` would reach clients
/// and, through the gateway, vendors.
pub fn trace_layer() -> TraceLayer<
    SharedClassifier<ServerErrorsAsFailures>,
    MakeSpanWithRemoteParent,
    (),
    CustomOnResponse,
    DefaultOnBodyChunk,
    DefaultOnEos,
    CustomOnFailure,
> {
    TraceLayer::new_for_http()
        .make_span_with(MakeSpanWithRemoteParent)
        .on_request(())
        .on_response(CustomOnResponse::new_with_threshold(SLOW_REQUEST))
        .on_failure(CustomOnFailure)
}
