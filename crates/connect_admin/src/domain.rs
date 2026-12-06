//! `/admin`'s and the operator API's domain: the TOTP second factor, operator
//! keys, and what the admin page reads.

pub mod dashboard;
pub mod models;
pub mod operator;
pub mod ports;
pub mod sign_in;
pub mod totp;
