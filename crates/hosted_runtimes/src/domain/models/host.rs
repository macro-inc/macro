//! Hosts: what each one holds, how it registers, and how the control plane
//! reaches it.

use chrono::{DateTime, Utc};

use crate::domain::lifecycle::HostId;
use crate::domain::overcommit::{PlacementRefusal, PoolLimits, StoragePool};

/// A host's unique name, as its row and its agent know it: 1 to 63 ASCII
/// letters, digits, `.`, `_` or `-`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HostName(String);

/// A name that cannot be a host's.
#[derive(Debug, thiserror::Error)]
#[error("a host name is 1 to 63 ASCII letters, digits, '.', '_' or '-'")]
pub struct InvalidHostName;

impl HostName {
    /// Validate a host name.
    pub fn try_new(value: &str) -> Result<Self, InvalidHostName> {
        if value.is_empty()
            || value.len() > 63
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        {
            return Err(InvalidHostName);
        }
        Ok(Self(value.to_owned()))
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for HostName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// A fleet host, counted in resource units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    /// Stable resource identity.
    pub id: HostId,
    /// Unique name.
    pub name: HostName,
    /// Units available for awake guests.
    pub awake_capacity_units: u32,
    /// Units available for purchase.
    pub sold_capacity_units: u32,
}

/// What a host's reservations and computers hold against its capacity, with
/// the same holdings `ComputerRepo::reserve` counts: every reservation and
/// every computer until release, running or stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostAllocation {
    /// The host and its capacity.
    pub host: Host,
    /// Units held against [`Host::sold_capacity_units`].
    pub sold_units: u32,
    /// Virtual CPUs sold on the host.
    pub vcpus: u32,
    /// Memory in GiB sold on the host.
    pub memory_gib: u32,
    /// Root disk in GiB sold on the host.
    pub disk_gib: u32,
    /// Its storage pool as it last reported it.
    pub pool: StoragePool,
    /// How full that pool may be before nothing new is placed on it.
    pub pool_limits: PoolLimits,
}

impl HostAllocation {
    /// Whether a computer of `units` fits on the host while awake.
    pub fn runs(&self, units: u32) -> bool {
        units <= self.host.awake_capacity_units
    }

    /// Whether the host can sell a computer of `units`: it runs it and has
    /// that much sold capacity left.
    pub fn sells(&self, units: u32) -> bool {
        self.runs(units) && self.sold_units + units <= self.host.sold_capacity_units
    }

    fn units_left(&self) -> u32 {
        self.host
            .sold_capacity_units
            .saturating_sub(self.sold_units)
    }
}

/// Where a new computer goes, as `ComputerRepo::reserve` decides it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    /// The host it is placed on; `None` when no host can take it (sold out).
    pub host: Option<HostId>,
    /// The hosts that sell it but were passed over before `host` was
    /// found, each with why its storage pool refused.
    pub passed_over: Vec<(HostId, PlacementRefusal)>,
}

/// Place a new computer of `units` at `now`: of the hosts that sell it, the
/// one with the most sold capacity left (the lowest id on a tie) whose
/// storage pool admits a new computer ([`PoolLimits::admit`]).
pub fn place(hosts: &[HostAllocation], units: u32, now: DateTime<Utc>) -> Placement {
    let mut ranked: Vec<&HostAllocation> = hosts.iter().filter(|host| host.sells(units)).collect();
    ranked.sort_by_key(|host| {
        (
            std::cmp::Reverse(host.units_left()),
            host.host.id.into_inner(),
        )
    });

    let mut passed_over = Vec::new();
    for host in ranked {
        match host.pool_limits.admit(host.pool, now) {
            Ok(()) => {
                return Placement {
                    host: Some(host.host.id),
                    passed_over,
                };
            }
            Err(refusal) => passed_over.push((host.host.id, refusal)),
        }
    }
    Placement {
        host: None,
        passed_over,
    }
}

/// What a host reports when it registers: its hardware. How far it may be
/// overcommitted is its row's own settings
/// ([`crate::domain::overcommit::OvercommitPolicy`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRegistration {
    /// Unique name.
    pub name: HostName,
    /// Logical CPUs.
    pub vcpus: u32,
    /// Memory in GiB.
    pub memory_gb: u32,
}

/// How the control plane reaches a Firecracker host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostConnection {
    /// The host agent's base URL.
    pub endpoint: url::Url,
    /// The host agent's self-signed certificate, pinned by the client.
    pub server_certificate_pem: String,
}

/// A host row, as the operator drives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRecord {
    /// Stable resource identity.
    pub id: HostId,
    /// Unique name.
    pub name: HostName,
    /// Where its agent is: every Firecracker host has one; `None` for the
    /// local Docker host its control plane's environment configures.
    pub connection: Option<HostConnection>,
    /// How many of its fleet effects (creates, starts) run at once.
    pub max_concurrent_starts: u32,
}
