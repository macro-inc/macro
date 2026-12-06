//! `/admin` and the operator API's gate over HTTP.

mod admin;
mod operator_auth;

#[cfg(feature = "test-support")]
pub use admin::test_items;
pub use admin::{Admin, router as admin_router};
pub use operator_auth::{OPERATOR_OTP_HEADER, operator_auth};
