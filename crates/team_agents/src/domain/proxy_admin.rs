//! The `proxies` area of the teammates control plane (`POST /internal/admin`):
//! import residential proxies from a provider's list, read the pool's
//! counts, and serve the waiting line now. [`ProxyCommand`] in,
//! [`ProxyOutcome`] out, run by [`ProxyAdmin::run`] over the pool
//! ([`BrowserProxyService`]), which encrypts the sign-ins with its own KMS
//! grant.
//!
//! Outcomes are counts only. The list is never logged or echoed: its
//! `Debug` names only how many lines it has, and a refused list names line
//! numbers, never their text.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::domain::browser_network::{ProxyCountry, ProxyScheme};
use crate::domain::browser_proxies::{
    BrowserProxyService, ImportReport, PoolCounts, lapses_after, parse_proxy_list,
};
use crate::domain::models::TeamAgentError;

#[cfg(test)]
mod test;

/// A provider's list: `host:port:username:password` per line, blank lines
/// and `#` comments skipped. Wiped when dropped; never shown.
#[derive(Clone, Default)]
pub struct ProxyLines(Zeroizing<Vec<String>>);

impl PartialEq for ProxyLines {
    fn eq(&self, other: &Self) -> bool {
        *self.0 == *other.0
    }
}

impl Eq for ProxyLines {}

impl Serialize for ProxyLines {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ProxyLines {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::<String>::deserialize(deserializer).map(Self::new)
    }
}

impl ProxyLines {
    /// These lines.
    pub fn new(lines: Vec<String>) -> Self {
        Self(Zeroizing::new(lines))
    }

    /// The lines as one list, wiped when dropped.
    fn list(&self) -> Zeroizing<String> {
        Zeroizing::new(self.0.join("\n"))
    }
}

impl std::fmt::Debug for ProxyLines {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "ProxyLines({} lines)", self.0.len())
    }
}

/// One `proxies` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, strum::EnumDiscriminants)]
#[serde(
    tag = "command",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[strum_discriminants(
    name(ProxyCommandKind),
    doc = "Which proxies command it is, for spans and tests.",
    derive(strum::EnumIter, strum::IntoStaticStr),
    strum(serialize_all = "camelCase")
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum ProxyCommand {
    /// Add or update proxies from a provider's list. A proxy already in the
    /// pool (by host, lowercased, and port) gets the list's sign-in, country
    /// and expiry, and is healthy again; a bad one listed unchanged is
    /// revived. A list naming one host:port twice with different sign-ins
    /// is refused. Waiting agents are served afterwards.
    Import {
        /// Where the list's exit IPs are (ISO 3166-1 alpha-2, e.g. `US`).
        #[cfg_attr(feature = "schema", schema(value_type = String))]
        country: ProxyCountry,
        /// How to talk to the proxies.
        #[cfg_attr(feature = "schema", schema(value_type = String))]
        scheme: ProxyScheme,
        /// The last day (UTC) the provider serves them; they lapse after.
        expires: Option<NaiveDate>,
        /// The list.
        #[cfg_attr(feature = "schema", schema(value_type = Vec<String>))]
        lines: ProxyLines,
        /// Check the list and count it; import nothing.
        dry_run: bool,
    },
    /// The pool's counts.
    Status {},
    /// Serve the whole waiting line now, rather than at the next round:
    /// until no proxy is free or no waiter whose computer is asking is left.
    Drain {},
}

impl ProxyCommand {
    /// Its kind, for spans and tests.
    pub fn kind(&self) -> ProxyCommandKind {
        ProxyCommandKind::from(self)
    }

    /// What it acts on, for spans: the pool, never a proxy.
    pub fn target(&self) -> Option<String> {
        None
    }
}

/// The pool's counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct ProxyCounts {
    /// Healthy, unlapsed proxies.
    pub usable: u32,
    /// Of those, leased.
    pub leased: u32,
    /// Of those, free.
    pub free: u32,
    /// Bad proxies.
    pub bad: u32,
    /// Proxies past their provider's expiry.
    pub lapsed: u32,
    /// Agents in line for a proxy.
    pub waiting: u32,
    /// Of those, the ones whose computer is asking now.
    pub waiting_asking: u32,
}

impl From<PoolCounts> for ProxyCounts {
    fn from(counts: PoolCounts) -> Self {
        Self {
            usable: counts.usable,
            leased: counts.leased,
            free: counts.free(),
            bad: counts.bad,
            lapsed: counts.lapsed,
            waiting: counts.waiting,
            waiting_asking: counts.waiting_asking,
        }
    }
}

/// What a [`ProxyCommand`] did: counts only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum ProxyOutcome {
    /// What an import did (`Import`).
    Imported {
        /// Proxies in the list, repeats dropped.
        read: u32,
        /// New proxies.
        added: u32,
        /// Proxies whose sign-in, country or expiry changed.
        rotated: u32,
        /// Bad proxies listed again unchanged, healthy again.
        revived: u32,
        /// Proxies already in the pool, unchanged.
        unchanged: u32,
        /// Waiting agents served afterwards.
        assigned: u32,
    },
    /// The proxies a valid list holds (`Import` with `dry_run`).
    WouldImport {
        /// Proxies in the list, repeats dropped.
        read: u32,
    },
    /// The pool's counts (`Status`).
    Counts {
        /// The counts.
        counts: ProxyCounts,
    },
    /// What a drain did (`Drain`).
    Drained {
        /// Waiting agents served.
        assigned: u32,
        /// The pool's counts afterwards.
        counts: ProxyCounts,
    },
}

impl ProxyOutcome {
    fn imported(read: u32, report: ImportReport) -> Self {
        Self::Imported {
            read,
            added: report.added,
            rotated: report.rotated,
            revived: report.revived,
            unchanged: report.unchanged,
            assigned: report.assigned,
        }
    }
}

/// Why a proxies command failed.
#[derive(Debug, thiserror::Error)]
pub enum ProxyAdminError {
    /// The list or its expiry is not one the pool takes; names line numbers
    /// only.
    #[error("{0}")]
    List(String),
    /// The pool failed.
    #[error(transparent)]
    Pool(TeamAgentError),
}

/// The proxies commands over the pool.
pub struct ProxyAdmin<Pool> {
    pool: std::sync::Arc<Pool>,
}

impl<Pool: BrowserProxyService> ProxyAdmin<Pool> {
    /// The commands over `pool`.
    pub fn new(pool: std::sync::Arc<Pool>) -> Self {
        Self { pool }
    }

    /// Run one command.
    pub async fn run(&self, command: ProxyCommand) -> Result<ProxyOutcome, ProxyAdminError> {
        match command {
            ProxyCommand::Import {
                country,
                scheme,
                expires,
                lines,
                dry_run,
            } => {
                let expires_at = match expires {
                    Some(last_day) => Some(lapses_after(last_day).ok_or_else(|| {
                        ProxyAdminError::List("expires is out of range".to_owned())
                    })?),
                    None => None,
                };
                let proxies = parse_proxy_list(&lines.list(), country, scheme, expires_at)
                    .map_err(|error| ProxyAdminError::List(error.to_string()))?;
                let read = u32::try_from(proxies.len()).unwrap_or(u32::MAX);
                if dry_run {
                    return Ok(ProxyOutcome::WouldImport { read });
                }
                let report = self
                    .pool
                    .import(proxies)
                    .await
                    .map_err(ProxyAdminError::Pool)?;
                Ok(ProxyOutcome::imported(read, report))
            }
            ProxyCommand::Status {} => Ok(ProxyOutcome::Counts {
                counts: self.counts().await?,
            }),
            ProxyCommand::Drain {} => {
                let assigned = self.pool.drain().await.map_err(ProxyAdminError::Pool)?;
                Ok(ProxyOutcome::Drained {
                    assigned,
                    counts: self.counts().await?,
                })
            }
        }
    }

    async fn counts(&self) -> Result<ProxyCounts, ProxyAdminError> {
        Ok(self
            .pool
            .counts()
            .await
            .map_err(ProxyAdminError::Pool)?
            .into())
    }
}
