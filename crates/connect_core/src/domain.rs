//! The shared kernel's domain: errors, values and ports every context uses.

pub mod error;
pub mod models;
pub mod ports;
pub mod routes;
pub mod vendor;

pub use error::{Error, MailError};
pub use models::{CustomerApiKey, Grant, hash_user, log_app_id, validate_origin};
