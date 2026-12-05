//! Whether the host can take computers now: the checks the upkeep runs
//! and reports as `firecracker_host.ready` and on the gRPC health service
//! (`HostControl` serving only while ready).

use std::sync::Arc;

use crate::domain::health::HealthReport;
use crate::domain::ports::{Disks, Goldens, Machines, Store};
use crate::domain::service::{HostProbe, HostService};
use crate::outbound::host_checks::HostChecks;

/// What the checks read.
pub struct Health<S, D, G, M, P> {
    /// The agent.
    pub service: Arc<HostService<S, D, G, M, P>>,
    /// The host's checks.
    pub checks: HostChecks,
}

impl<S, D, G, M, P> Health<S, D, G, M, P>
where
    S: Store,
    D: Disks,
    G: Goldens,
    M: Machines,
    P: HostProbe,
{
    /// Run every check now.
    pub async fn report(&self) -> (HealthReport, Option<crate::domain::metrics::StorageUsage>) {
        let host = self.checks.run().await;
        let mut checks = self.service.service_checks();
        checks.extend(host.checks);
        (HealthReport::new(checks), host.storage)
    }
}
