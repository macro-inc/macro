//! One port per area: the owning crate's admin service, adapted in
//! [`crate::outbound`].

use std::future::Future;

use hosted_runtimes::domain::runtime_admin::{RuntimeCommand, RuntimeOutcome};

use crate::domain::AdminError;

/// The `runtime` area.
pub trait RuntimeArea: Send + Sync + 'static {
    /// Run one runtime command.
    fn run(
        &self,
        command: RuntimeCommand,
    ) -> impl Future<Output = Result<RuntimeOutcome, AdminError>> + Send;
}
