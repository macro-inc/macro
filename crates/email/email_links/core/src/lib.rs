//! Email links: the `email_links` row behind every connected inbox, its
//! connection history and its Gmail history cursor, as models and ports.
//!
//! Thin callers (calendar, authentication, search) depend on this crate and
//! `email_links_outbound` alone, never on the email domain's larger crates.
#![deny(missing_docs)]

pub mod models;
pub mod ports;
