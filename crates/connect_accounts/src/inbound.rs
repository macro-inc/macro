//! Accounts over HTTP: a customer's account, keys and usage, the operator API
//! that provisions customers, signup and email verification, and the
//! customer-key middleware every protected route runs.

mod accounts;
mod auth;
mod axum_router;
mod email_verification;
mod filters;
mod signup;

pub use auth::{ApiKeyId, EmailUnverified, customer_auth, meter, require_verified_email};
pub use axum_router::{
    AccountsApi, AccountsState, customer_router, operator_router, public_router,
};
#[cfg(feature = "test-support")]
pub use signup::page as signup_page;
