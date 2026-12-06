//! The `hosts` area of the teammates control plane (`POST /internal/admin`):
//! list the Firecracker hosts, register one, and edit a host's admission and
//! overcommit settings. [`HostCommand`] in, [`HostOutcome`] out, run by
//! [`HostAdmin::run`].
//!
//! A host is registered not admitting: it takes purchases only once its
//! agent has reported its hardware and the operator turns admitting on. An
//! edit names the settings it was decided from and changes nothing when
//! they changed since. Admission reads a host's row on every start; the
//! next registration (every minute) recomputes its units, and the next
//! overcommit pass sends its watermarks to the host agent.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::ids::HostId;
use crate::domain::models::HostName;
use crate::domain::overcommit::{
    InvalidOvercommitPolicy, LiveMemoryLimits, OvercommitPolicy, Percent, PoolLimits, Watermarks,
};
use crate::domain::ports::{HostAdminRepo, HostSettingsWrite};

#[cfg(test)]
mod test;

/// What an operator sets on a host: whether it takes purchases, how many
/// of its fleet effects run at once, and how far it is overcommitted (see
/// `docs/runbooks/computer-overcommit.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct HostSettings {
    /// Whether new purchases may be placed on it; its computers keep
    /// running either way.
    pub admitting: bool,
    /// Fleet effects (creates, starts) and wakes at once on the host.
    pub max_concurrent_starts: u32,
    /// Awake vCPUs per vCPU left after the reserve, in percent.
    pub cpu_allocation_percent: u32,
    /// Awake memory per GiB left after the reserve, in percent.
    pub ram_allocation_percent: u32,
    /// vCPUs kept for the host itself.
    pub reserved_vcpus: u32,
    /// Memory in GiB kept for the host itself.
    pub reserved_memory_gib: u32,
    /// Computers sold per awake one.
    pub oversell_factor: u32,
    /// Relief stops under this share of host memory, in percent.
    pub memory_low_watermark_percent: u32,
    /// The host admits no start at or above this share, in percent.
    pub memory_high_watermark_percent: u32,
    /// No start may take resident memory past this share, in percent.
    pub memory_hard_ceiling_percent: u32,
    /// What a restored computer adds before it is measured, in MiB.
    pub start_resident_memory_mib: u64,
    /// How long a computer must be idle before relief may hibernate it.
    pub minimum_idle_seconds: u32,
    /// How old the host's memory report may be and still admit starts.
    pub memory_report_freshness_seconds: u32,
    /// No new computer is placed on it while its storage pool is used
    /// above this share, in percent.
    pub pool_ceiling_percent: u32,
}

/// Why [`HostSettings`] cannot be a host's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidHostSettings {
    /// The overcommit settings are incoherent.
    #[error(transparent)]
    Overcommit(#[from] InvalidOvercommitPolicy),
    /// A host that runs no effect at once never starts a computer.
    #[error("max concurrent starts must be at least 1")]
    NoStarts,
    /// A value does not fit the row.
    #[error("{0} is too large")]
    TooLarge(&'static str),
}

impl HostSettings {
    /// Settings the row's constraints and admission accept: positive
    /// ratios and starts, rising watermarks, positive durations, a pool
    /// ceiling of 1 to 100 percent.
    pub fn validate(self) -> Result<Self, InvalidHostSettings> {
        if self.max_concurrent_starts == 0 {
            return Err(InvalidHostSettings::NoStarts);
        }
        let columns: [(&'static str, u32); 11] = [
            ("maxConcurrentStarts", self.max_concurrent_starts),
            ("cpuAllocationPercent", self.cpu_allocation_percent),
            ("ramAllocationPercent", self.ram_allocation_percent),
            ("reservedVcpus", self.reserved_vcpus),
            ("reservedMemoryGib", self.reserved_memory_gib),
            ("oversellFactor", self.oversell_factor),
            (
                "memoryLowWatermarkPercent",
                self.memory_low_watermark_percent,
            ),
            (
                "memoryHighWatermarkPercent",
                self.memory_high_watermark_percent,
            ),
            ("memoryHardCeilingPercent", self.memory_hard_ceiling_percent),
            ("minimumIdleSeconds", self.minimum_idle_seconds),
            (
                "memoryReportFreshnessSeconds",
                self.memory_report_freshness_seconds,
            ),
        ];
        if let Some((name, _)) = columns
            .iter()
            .find(|(_, value)| i32::try_from(*value).is_err())
        {
            return Err(InvalidHostSettings::TooLarge(name));
        }
        if i64::try_from(self.start_resident_memory_mib).is_err() {
            return Err(InvalidHostSettings::TooLarge("startResidentMemoryMib"));
        }
        let live_memory = LiveMemoryLimits::new(
            Watermarks {
                low: Percent::new(self.memory_low_watermark_percent),
                high: Percent::new(self.memory_high_watermark_percent),
                hard_ceiling: Percent::new(self.memory_hard_ceiling_percent),
            },
            self.start_resident_memory_mib,
            chrono::Duration::seconds(i64::from(self.minimum_idle_seconds)),
            chrono::Duration::seconds(i64::from(self.memory_report_freshness_seconds)),
        )?;
        OvercommitPolicy {
            cpu_allocation_ratio: Percent::new(self.cpu_allocation_percent),
            ram_allocation_ratio: Percent::new(self.ram_allocation_percent),
            reserved_vcpus: self.reserved_vcpus,
            reserved_memory_gib: self.reserved_memory_gib,
            oversell_factor: self.oversell_factor,
            live_memory,
        }
        .validate()?;
        PoolLimits::new(
            Percent::new(self.pool_ceiling_percent),
            live_memory.report_freshness(),
        )?;
        Ok(self)
    }
}

/// A host as the operator sees it: its settings, what it reported and what
/// it holds. Never its certificate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct HostState {
    /// Its id.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub id: HostId,
    /// Its unique name, its agent's `networking.hostName`.
    pub name: String,
    /// Its agent's base URL; `None` for the local Docker host its control
    /// plane's environment configures.
    pub endpoint: Option<String>,
    /// What the operator set.
    pub settings: HostSettings,
    /// Units awake computers may hold, from its last registration.
    pub awake_capacity_units: u32,
    /// Units that may be sold, from its last registration.
    pub sold_capacity_units: u32,
    /// Its vCPUs, once its agent reported them.
    pub total_vcpus: Option<u32>,
    /// Its memory in MiB, once its agent reported it.
    pub total_memory_mib: Option<u64>,
    /// Its resident memory in MiB at its last report.
    pub resident_memory_mib: Option<u64>,
    /// When it last reported its memory.
    pub memory_reported_at: Option<DateTime<Utc>>,
    /// Bytes used of its storage pool at its last reading; `None` while its
    /// agent has not measured the pool.
    pub pool_used_bytes: Option<u64>,
    /// Its storage pool's size at that reading.
    pub pool_total_bytes: Option<u64>,
    /// When its agent took that reading.
    pub pool_measured_at: Option<DateTime<Utc>>,
    /// Computers on it that are not being destroyed.
    pub computers: u32,
    /// When it was registered.
    pub registered_at: DateTime<Utc>,
}

/// A host to register: where its agent is and the certificate it pins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewHost {
    /// Its name, its agent's `networking.hostName`.
    pub name: HostName,
    /// Its agent's base URL.
    pub endpoint: url::Url,
    /// Its agent's self-signed certificate (public).
    pub server_certificate_pem: String,
}

/// One `hosts` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, strum::EnumDiscriminants)]
#[serde(
    tag = "command",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[strum_discriminants(
    name(HostCommandKind),
    doc = "Which hosts command it is, for spans and tests.",
    derive(strum::EnumIter, strum::IntoStaticStr),
    strum(serialize_all = "camelCase")
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum HostCommand {
    /// Every host, oldest first.
    List {},
    /// Register a Firecracker host, not admitting, with the measured
    /// overcommit defaults. Its agent reports its hardware once the
    /// harness reaches it.
    Register {
        /// Its name: its agent's `networking.hostName`.
        name: String,
        /// Its agent's base URL, `https://<address>:8444`.
        endpoint: String,
        /// Its agent's `server.crt`, PEM (public).
        server_certificate_pem: String,
    },
    /// Replace a host's settings, only while they are still `expected`.
    Edit {
        /// The host's name.
        host: String,
        /// The settings the operator read.
        expected: HostSettings,
        /// The settings to write.
        settings: HostSettings,
        /// The host's name as the operator typed it.
        confirm: String,
        /// Check the edit and answer the host as it would be; change
        /// nothing.
        dry_run: bool,
    },
}

impl HostCommand {
    /// Its kind, for spans and tests.
    pub fn kind(&self) -> HostCommandKind {
        HostCommandKind::from(self)
    }

    /// The host it acts on, for spans.
    pub fn target(&self) -> Option<String> {
        match self {
            Self::List {} => None,
            Self::Register { name, .. } => Some(name.clone()),
            Self::Edit { host, .. } => Some(host.clone()),
        }
    }
}

/// What a [`HostCommand`] did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum HostOutcome {
    /// Every host (`List`).
    Hosts {
        /// The hosts, oldest first.
        hosts: Vec<HostState>,
    },
    /// The host as it now is (`Register`, `Edit`).
    Host {
        /// The host.
        host: HostState,
    },
    /// The host as the edit would leave it (`Edit` with `dry_run`).
    WouldEdit {
        /// The host.
        host: HostState,
    },
}

/// Why a hosts command failed.
#[derive(Debug, thiserror::Error)]
pub enum HostAdminError<Err: std::error::Error + Send + Sync + 'static> {
    /// The name is not a host name.
    #[error("{0}")]
    Name(#[from] crate::domain::models::InvalidHostName),
    /// The endpoint is not an https URL.
    #[error("the endpoint is not an https URL")]
    Endpoint,
    /// The certificate is not one PEM certificate.
    #[error("the server certificate is not a PEM certificate")]
    Certificate,
    /// The settings are not ones a host can have.
    #[error(transparent)]
    Settings(#[from] InvalidHostSettings),
    /// The command's `confirm` is not the host it acts on.
    #[error("not confirmed: type {0} exactly to confirm")]
    Unconfirmed(String),
    /// A host already has the name.
    #[error("host {0} is already registered")]
    Exists(String),
    /// No host has the name.
    #[error("no host {0}")]
    NotFound(String),
    /// The host's settings are no longer what the operator read.
    #[error("host {host}'s settings changed since they were read: read them again and retry")]
    Changed {
        /// The host.
        host: String,
        /// Its settings now.
        current: Box<HostSettings>,
    },
    /// Storage failed.
    #[error("host storage failed")]
    Storage(#[source] Err),
}

/// The result of a hosts command.
pub type HostAdminResult<T, Err> = Result<T, HostAdminError<Err>>;

/// The hosts commands over host storage.
pub struct HostAdmin<Repo> {
    repo: Repo,
}

impl<Repo: HostAdminRepo> HostAdmin<Repo> {
    /// The commands over `repo`.
    pub fn new(repo: Repo) -> Self {
        Self { repo }
    }

    /// Run one command.
    pub async fn run(&self, command: HostCommand) -> HostAdminResult<HostOutcome, Repo::Err> {
        match command {
            HostCommand::List {} => Ok(HostOutcome::Hosts {
                hosts: self
                    .repo
                    .host_states()
                    .await
                    .map_err(HostAdminError::Storage)?,
            }),
            HostCommand::Register {
                name,
                endpoint,
                server_certificate_pem,
            } => {
                let host = new_host(&name, &endpoint, server_certificate_pem)?;
                let registered = self
                    .repo
                    .insert_host(&host)
                    .await
                    .map_err(HostAdminError::Storage)?
                    .ok_or(HostAdminError::Exists(name))?;
                Ok(HostOutcome::Host { host: registered })
            }
            HostCommand::Edit {
                host,
                expected,
                settings,
                confirm,
                dry_run,
            } => {
                if confirm != host {
                    return Err(HostAdminError::Unconfirmed(host));
                }
                let name = HostName::try_new(&host)?;
                let settings = settings.validate()?;
                if dry_run {
                    let mut state = self
                        .repo
                        .host_states()
                        .await
                        .map_err(HostAdminError::Storage)?
                        .into_iter()
                        .find(|state| state.name == name.as_str())
                        .ok_or_else(|| HostAdminError::NotFound(host.clone()))?;
                    if state.settings != expected {
                        return Err(HostAdminError::Changed {
                            host,
                            current: Box::new(state.settings),
                        });
                    }
                    state.settings = settings;
                    return Ok(HostOutcome::WouldEdit { host: state });
                }
                match self
                    .repo
                    .set_host_settings(&name, &expected, &settings)
                    .await
                    .map_err(HostAdminError::Storage)?
                {
                    HostSettingsWrite::Written(state) => Ok(HostOutcome::Host { host: *state }),
                    HostSettingsWrite::Changed(current) => Err(HostAdminError::Changed {
                        host,
                        current: Box::new(current),
                    }),
                    HostSettingsWrite::NotFound => Err(HostAdminError::NotFound(host)),
                }
            }
        }
    }
}

/// A registration's host, refused unless its name is a host name, its
/// endpoint an https URL and its certificate one PEM certificate.
fn new_host<Err: std::error::Error + Send + Sync + 'static>(
    name: &str,
    endpoint: &str,
    server_certificate_pem: String,
) -> HostAdminResult<NewHost, Err> {
    let name = HostName::try_new(name)?;
    let endpoint = url::Url::parse(endpoint).map_err(|_| HostAdminError::Endpoint)?;
    if endpoint.scheme() != "https" || endpoint.host().is_none() {
        return Err(HostAdminError::Endpoint);
    }
    let pem = server_certificate_pem.trim();
    if !(pem.starts_with("-----BEGIN CERTIFICATE-----")
        && pem.ends_with("-----END CERTIFICATE-----")
        && pem.matches("-----BEGIN ").count() == 1)
    {
        return Err(HostAdminError::Certificate);
    }
    Ok(NewHost {
        name,
        endpoint,
        server_certificate_pem: format!("{pem}\n"),
    })
}
