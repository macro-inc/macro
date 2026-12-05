//! One port per area: the owning crate's admin service, adapted in
//! [`crate::outbound`].

use std::future::Future;

use hosted_runtimes::domain::runtime_admin::{RuntimeCommand, RuntimeOutcome};

use crate::domain::{AdminError, AuditRecord};

/// The `runtime` area.
pub trait RuntimeArea: Send + Sync + 'static {
    /// Run one runtime command.
    fn run(
        &self,
        command: RuntimeCommand,
    ) -> impl Future<Output = Result<RuntimeOutcome, AdminError>> + Send;
}

/// The append-only audit log of admin commands.
pub trait AdminAudit: Send + Sync + 'static {
    /// The error a write fails with.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Append `record`.
    fn record(&self, record: AuditRecord) -> impl Future<Output = Result<(), Self::Err>> + Send;
}
