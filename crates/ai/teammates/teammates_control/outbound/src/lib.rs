#![deny(missing_docs)]
//! Part of `teammates_control`: the outbound adapters: the admin audit log in
//! MacroDB and the `mail` area's client of email_service.

pub mod mail;
mod pg_audit;

pub use pg_audit::PgAdminAudit;
