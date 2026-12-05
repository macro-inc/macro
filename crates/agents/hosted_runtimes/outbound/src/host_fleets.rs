//! [`Fleets`] for a control plane: a [`FirecrackerFleet`] per host row with
//! a connection, built with this control plane's Firecracker settings, and,
//! for a local stack, the Docker home fleet its environment configures.
//!
//! Rows are read by the operator on each pass; an unchanged row keeps its
//! client, a changed one gets a new client. A row this control plane cannot
//! drive (no Firecracker settings, or no connection) is an error for that
//! host only, never a silent skip.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use hosted_runtimes_core::guest::command::SharedGuestCommands;
use hosted_runtimes_core::ids::{ComputerId, HostId};
use hosted_runtimes_core::image::{GuestImage, GuestImages};
use hosted_runtimes_core::models::{ControlPlaneId, HostRecord};
use hosted_runtimes_core::ports::{FleetHandle, Fleets};
use hosted_runtimes_core::runtime_update::{
    GuestRuntimeUpdate, GuestRuntimeUpdateReport, RuntimeBundle, RuntimeUpdateProgress,
};
use crate::configured_fleet::ConfiguredFleet;
use crate::firecracker_fleet::{
    FirecrackerFleet, FirecrackerFleetConfig, FirecrackerFleetError,
};
use crate::guest_runtime_update::{GuestSocketRuntimeUpdate, GuestSocketUpdateError};
use firecracker_host_api::client::HostEndpoint;
use hosted_runtimes_core::ids::HostId;
use hosted_runtimes_core::image::{GuestImage, GuestImages};
use hosted_runtimes_core::models::{ControlPlaneId, HostRecord};
use hosted_runtimes_core::ports::{FleetHandle, Fleets};

#[cfg(test)]
mod test;

/// What this control plane needs to drive Firecracker hosts.
#[derive(Clone)]
pub struct FirecrackerSettings {
    /// Owner identity shared by control-plane replicas.
    pub control_plane_id: ControlPlaneId,
    /// Our client certificate chain, PEM, trusted by every host agent.
    pub client_cert_pem: String,
    /// Our client key, PEM.
    pub client_key_pem: zeroize::Zeroizing<String>,
    /// Time to connect to a host agent.
    pub connect_timeout: Duration,
    /// Time for a whole request.
    pub request_timeout: Duration,
    /// Image names new computers are restored from.
    pub images: GuestImages<GuestImage>,
}

impl std::fmt::Debug for FirecrackerSettings {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FirecrackerSettings")
            .field("control_plane_id", &self.control_plane_id)
            .field("images", &self.images)
            .finish_non_exhaustive()
    }
}

/// Why a host row cannot be driven.
#[derive(Debug, thiserror::Error)]
pub enum HostFleetsError {
    /// This control plane has no Firecracker settings (a local Docker stack).
    #[error(
        "host {host} is a Firecracker host, and this control plane has no Firecracker settings"
    )]
    NoFirecracker {
        /// Host name.
        host: hosted_runtimes_core::models::HostName,
    },
    /// The row has no endpoint and server certificate.
    #[error("host {host} has no endpoint and server certificate")]
    NoConnection {
        /// Host name.
        host: hosted_runtimes_core::models::HostName,
    },
    /// The client could not be built.
    #[error(transparent)]
    Firecracker(#[from] FirecrackerFleetError),
}

/// Every host's fleet, and the agent computers' runtime updates over their
/// guest daemons' sockets, whichever host holds them.
pub struct HostFleets {
    home: Option<ConfiguredFleet>,
    firecracker: Option<FirecrackerSettings>,
    built: Mutex<HashMap<HostId, (HostRecord, Arc<ConfiguredFleet>)>>,
    guest_runtime: Option<GuestSocketRuntimeUpdate<SharedGuestCommands>>,
}

impl HostFleets {
    /// Drive Firecracker host rows with `firecracker`, and the local `home`
    /// fleet when there is one.
    pub fn new(home: Option<ConfiguredFleet>, firecracker: Option<FirecrackerSettings>) -> Self {
        Self {
            home,
            firecracker,
            built: Mutex::new(HashMap::new()),
            guest_runtime: None,
        }
    }

    /// Update agent computers' runtimes through `commands`; without it every
    /// update fails, its result unknown.
    pub fn with_guest_commands(mut self, commands: SharedGuestCommands) -> Self {
        self.guest_runtime = Some(GuestSocketRuntimeUpdate::new(commands));
        self
    }

    fn guest_runtime(
        &self,
    ) -> Result<&GuestSocketRuntimeUpdate<SharedGuestCommands>, GuestSocketUpdateError> {
        self.guest_runtime
            .as_ref()
            .ok_or(GuestSocketUpdateError::NoGuestCommands)
    }
}

impl GuestRuntimeUpdate for HostFleets {
    type Err = GuestSocketUpdateError;

    async fn update_guest_runtime(
        &self,
        computer: ComputerId,
        update: uuid::Uuid,
        bundle: &RuntimeBundle,
        progress: tokio::sync::mpsc::UnboundedSender<RuntimeUpdateProgress>,
    ) -> Result<GuestRuntimeUpdateReport, Self::Err> {
        self.guest_runtime()?
            .update_guest_runtime(computer, update, bundle, progress)
            .await
    }

    async fn runtime_update_settled(&self, computer: ComputerId) -> Result<(), Self::Err> {
        self.guest_runtime()?.runtime_update_settled(computer).await
    }
}

impl HostFleets {
    fn build(&self, host: &HostRecord) -> Result<ConfiguredFleet, HostFleetsError> {
        let settings = self
            .firecracker
            .as_ref()
            .ok_or_else(|| HostFleetsError::NoFirecracker {
                host: host.name.clone(),
            })?;
        let connection = host
            .connection
            .as_ref()
            .ok_or_else(|| HostFleetsError::NoConnection {
                host: host.name.clone(),
            })?;
        Ok(ConfiguredFleet::Firecracker(FirecrackerFleet::new(
            &HostEndpoint {
                url: connection.endpoint.to_string(),
                client_certificate_pem: settings.client_cert_pem.clone(),
                client_key_pem: settings.client_key_pem.clone(),
                server_certificate_pem: connection.server_certificate_pem.clone(),
                connect_timeout: settings.connect_timeout,
                request_timeout: settings.request_timeout,
            },
            FirecrackerFleetConfig {
                control_plane_id: settings.control_plane_id.clone(),
                images: settings.images.clone(),
                host_name: host.name.clone(),
            },
        )?))
    }
}

impl Fleets for HostFleets {
    type Fleet = ConfiguredFleet;
    type Err = HostFleetsError;

    fn home(&self) -> Option<&ConfiguredFleet> {
        self.home.as_ref()
    }

    /// Every row with a connection is a Firecracker host; the home host is
    /// driven through its own environment.
    fn drives(&self, host: &HostRecord) -> bool {
        host.connection.is_some()
    }

    fn fleet(
        &self,
        host: &HostRecord,
    ) -> Result<FleetHandle<'_, ConfiguredFleet>, HostFleetsError> {
        let mut built = self
            .built
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((record, fleet)) = built.get(&host.id)
            && record == host
        {
            return Ok(FleetHandle::Host(Arc::clone(fleet)));
        }
        let fleet = Arc::new(self.build(host)?);
        built.insert(host.id, (host.clone(), Arc::clone(&fleet)));
        Ok(FleetHandle::Host(fleet))
    }
}
