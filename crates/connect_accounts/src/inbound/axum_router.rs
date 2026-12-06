//! The accounts routes, and the state they share.

use std::sync::Arc;

use axum::{
    Router,
    routing::{get, post},
};

use super::{accounts, email_verification, signup};
use crate::domain::{AccountRepository, Mailer};

/// What the accounts routes need.
#[derive(Clone)]
pub struct AccountsState {
    pub accounts: Arc<dyn AccountRepository>,
    /// Connect's outgoing mail: verification links for self-serve customers.
    pub mailer: Option<Arc<dyn Mailer>>,
    /// Signups allowed in 24 hours; `None` closes signup.
    pub signup_daily_limit: Option<u32>,
    /// The deployment's public URL, without a trailing slash.
    pub public_base: String,
}

/// Routes under the customer key: the customer's own account.
pub fn customer_router<S: Clone + Send + Sync + 'static>(state: AccountsState) -> Router<S> {
    Router::new()
        .route(
            "/v1/account",
            get(accounts::get_account).patch(accounts::update_account),
        )
        .route(
            "/v1/account/keys",
            get(accounts::list_keys).post(accounts::create_key),
        )
        .route(
            "/v1/account/keys/{key_id}",
            axum::routing::delete(accounts::revoke_key),
        )
        .route("/v1/account/usage", get(accounts::get_usage))
        .route(
            "/v1/account/email/verification",
            post(email_verification::resend),
        )
        .with_state(state)
}

/// Routes under the operator key: provisioning customers.
pub fn operator_router<S: Clone + Send + Sync + 'static>(state: AccountsState) -> Router<S> {
    Router::new()
        .route(
            "/v1/operator/customers",
            get(accounts::operator_list_customers).post(accounts::operator_create_customer),
        )
        .route(
            "/v1/operator/customers/{id}",
            get(accounts::operator_get_customer).patch(accounts::operator_update_customer),
        )
        .route(
            "/v1/operator/customers/{id}/keys",
            post(accounts::operator_create_key),
        )
        .route(
            "/v1/operator/customers/{id}/keys/{key_id}",
            axum::routing::delete(accounts::operator_revoke_key),
        )
        .route(
            "/v1/operator/customers/{id}/usage",
            get(accounts::operator_get_usage),
        )
        .with_state(state)
}

/// Public routes: signup and email verification.
pub fn public_router<S: Clone + Send + Sync + 'static>(state: AccountsState) -> Router<S> {
    Router::new()
        .merge(signup::routes())
        .merge(email_verification::routes())
        .with_state(state)
}

/// The accounts routes' OpenAPI paths.
#[derive(utoipa::OpenApi)]
#[openapi(paths(
    accounts::get_account,
    accounts::update_account,
    accounts::list_keys,
    accounts::create_key,
    accounts::revoke_key,
    accounts::get_usage,
    accounts::operator_create_customer,
    accounts::operator_list_customers,
    accounts::operator_get_customer,
    accounts::operator_update_customer,
    accounts::operator_create_key,
    accounts::operator_revoke_key,
    accounts::operator_get_usage,
    signup::signup,
    email_verification::resend
))]
pub struct AccountsApi;
