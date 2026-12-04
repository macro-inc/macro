//! One port per area: the owning crate's admin service, adapted in this
//! crate (`runtime_area`).

use std::future::Future;

use hosted_runtimes_core::runtime_admin::{RuntimeCommand, RuntimeOutcome};

use crate::AdminError;

/// The `runtime` area.
pub trait RuntimeArea: Send + Sync + 'static {
    /// Run one runtime command.
    fn run(
        &self,
        command: RuntimeCommand,
    ) -> impl Future<Output = Result<RuntimeOutcome, AdminError>> + Send;
}
