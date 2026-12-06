//! The accounts routes, and the state they share.

use std::sync::Arc;

use axum::{
    Router,
    routing::{get, post},
};

use super::{accounts, email_verification, signup};
use crate::domain::{AccountRepository, AccountsService, IpLimiter, Mailer};

/// What the accounts routes need.
#[derive(Clone)]
pub struct AccountsState {
    /// Customers, keys, usage and verification links.
    pub accounts: Arc<dyn AccountRepository>,
    /// Connect's outgoing mail: verification links for self-serve customers.
    pub mailer: Option<Arc<dyn Mailer>>,
    /// Signups allowed in 24 hours; `None` closes signup.
    pub signup_daily_limit: Option<u32>,
    /// The deployment's public URL, without a trailing slash.
    pub public_base: String,
}

/// What the handlers share, built once per router: the service over the
/// state's ports, the page settings, and signup's per-IP limiter.
#[derive(Clone)]
pub(crate) struct ApiState {
    pub(crate) service: Arc<AccountsService>,
    /// Signups allowed in 24 hours; `None` closes signup.
    pub(crate) signup_daily_limit: Option<u32>,
    /// The deployment's public URL, for the pages' links.
    pub(crate) public_base: String,
    /// One per router: `/v1/signup` and `/signup` count together.
    pub(crate) limiter: Arc<IpLimiter>,
}

impl ApiState {
    fn new(state: AccountsState) -> Self {
        Self {
            service: Arc::new(AccountsService::new(
                state.accounts,
                state.mailer,
                state.public_base.clone(),
            )),
            signup_daily_limit: state.signup_daily_limit,
            public_base: state.public_base,
            limiter: Arc::new(IpLimiter::default()),
        }
    }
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
        .with_state(ApiState::new(state))
}

/// Routes under the operator key: provisioning and managing customers.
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
        .with_state(ApiState::new(state))
}

/// Public routes: signup and email verification.
pub fn public_router<S: Clone + Send + Sync + 'static>(state: AccountsState) -> Router<S> {
    Router::new()
        .merge(signup::routes())
        .merge(email_verification::routes())
        .with_state(ApiState::new(state))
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
