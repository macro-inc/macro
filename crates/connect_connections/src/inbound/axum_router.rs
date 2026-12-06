//! Connections: the catalog, the connect flow and its OAuth callback, and a
//! customer's connections and users.

use std::sync::Arc;

use axum::{
    Router,
    routing::{get, post},
};
use connect_registry::App;

use super::{catalog, connect, connections as listing, customer_clients, funnel, oauth};
use crate::domain::{ConnectionsService, Customers, oauth::OAuthService};
use connect_core::domain::routes::{CONNECT_SESSIONS_ROUTE, TOKEN_ROUTE};

/// What the connections routes need.
#[derive(Clone)]
pub struct ConnectionsState {
    /// The registry's apps.
    pub apps: &'static [App],
    /// A customer's connections and users.
    pub connections: Arc<ConnectionsService>,
    /// The OAuth flow.
    pub oauth: Arc<OAuthService>,
    /// Customer accounts, to count active users.
    pub customers: Arc<dyn Customers>,
}

/// Routes under the customer key: a customer's connections, users and own
/// OAuth clients.
pub fn customer_router<S: Clone + Send + Sync + 'static>(state: ConnectionsState) -> Router<S> {
    Router::new()
        .route("/v1/connections", get(listing::list_customer_connections))
        .route("/v1/users", get(listing::list_users))
        .route("/v1/connections/summary", get(listing::connections_summary))
        .route(
            "/v1/users/{external_user_id}/connections",
            get(listing::list_connections),
        )
        .route(
            "/v1/users/{external_user_id}/connections/{app_id}",
            axum::routing::delete(listing::delete_connection),
        )
        .merge(customer_clients::routes())
        .with_state(state)
}

/// Routes under the customer key that reach users' tools, which a self-serve
/// customer reaches only once its email is proven.
pub fn gated_router<S: Clone + Send + Sync + 'static>(state: ConnectionsState) -> Router<S> {
    Router::new()
        .route(
            CONNECT_SESSIONS_ROUTE,
            post(connect::create_connect_session),
        )
        .route(TOKEN_ROUTE, get(listing::export_token))
        .with_state(state)
}

/// Routes under the operator key: the connect funnel.
pub fn operator_router<S: Clone + Send + Sync + 'static>(state: ConnectionsState) -> Router<S> {
    Router::new()
        .route(funnel::ROUTE, get(funnel::operator_funnel))
        .with_state(state)
}

/// Public routes: the catalog, the connect pages, and the OAuth client
/// documents and callbacks.
pub fn public_router<S: Clone + Send + Sync + 'static>(state: ConnectionsState) -> Router<S> {
    Router::new()
        .route("/connected", get(connect::connected_page))
        .route("/v1/catalog", get(catalog::catalog))
        .route("/v1/catalog/{id}", get(catalog::catalog_app))
        .route("/v1/catalog/{id}/icon.svg", get(catalog::icon))
        .route(
            "/v1/connect/{token}",
            get(connect::authorize_connect).post(connect::save_connect_form),
        )
        .route(
            "/v1/oauth/client-metadata.json",
            get(oauth::client_metadata),
        )
        .route(
            "/v1/oauth/clients/{partition}/client-metadata.json",
            get(oauth::partition_client_metadata),
        )
        .route("/v1/oauth/callback", get(oauth::oauth_callback))
        // A customer's own DCR callback; the state says everything else.
        .route("/v1/oauth/callback/{partition}", get(oauth::oauth_callback))
        .with_state(state)
}

/// The connections routes' OpenAPI paths. The handlers are named bare, as
/// the service's one document always named them, so they carry no tag.
mod api {
    use crate::inbound::{
        catalog::*, connect::*, connections::*, customer_clients, funnel, oauth::*,
    };

    #[derive(utoipa::OpenApi)]
    #[openapi(paths(
        catalog,
        catalog_app,
        icon,
        list_connections,
        list_customer_connections,
        list_users,
        connections_summary,
        delete_connection,
        export_token,
        create_connect_session,
        authorize_connect,
        save_connect_form,
        client_metadata,
        partition_client_metadata,
        oauth_callback,
        funnel::operator_funnel,
        customer_clients::set_client,
        customer_clients::list_clients,
        customer_clients::delete_client
    ))]
    /// The connections routes' part of `/openapi.json`.
    pub struct ConnectionsApi;
}

pub use api::ConnectionsApi;
