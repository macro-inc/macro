//! Each area's port over its owning crate's admin service.

pub mod mail;
mod pg_audit;
mod runtime;

pub use pg_audit::PgAdminAudit;
