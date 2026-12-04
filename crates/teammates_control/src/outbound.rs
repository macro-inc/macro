//! Each area's port over its owning crate's admin service.

mod images;
mod pg_audit;
mod runtime;

pub use pg_audit::PgAdminAudit;
