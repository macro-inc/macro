//! Connections over HTTP: the catalog, the connect flow and its OAuth
//! callback, a customer's connections, users and own OAuth clients, and the
//! operator's connect funnel.

mod axum_router;
mod catalog;
mod connect;
mod connections;
mod customer;
mod customer_clients;
mod funnel;
mod oauth;

pub use axum_router::{
    ConnectionsApi, ConnectionsState, customer_router, gated_router, operator_router, public_router,
};
pub use catalog::catalog_entries;
#[cfg(feature = "test-support")]
pub use {
    catalog::{catalog, icon},
    connect::{
        api_key_page, connect_failed_page, customer_app_page, expired_connect_page_html,
        installed_page_html, onward, org_setup_page, tenant_client_page, tenant_page,
    },
    oauth::{CallbackPage, CallbackQuery, callback_page},
};
