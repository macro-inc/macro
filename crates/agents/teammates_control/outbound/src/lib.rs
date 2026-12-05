#![deny(missing_docs)]
//! Part of `teammates_control`: the outbound adapters: the admin audit log in
//! MacroDB.

mod pg_audit;

pub use pg_audit::PgAdminAudit;
