//! The pool's types: proxies as stored and imported, leases, checks, counts
//! and the events an agent's Activity shows.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use std::num::NonZeroU16;

use crate::domain::browser_network::{
    FallbackReason, Host, ProxyCountry, ProxyScheme, ProxySecret,
};

/// A proxy's sign-in, decrypted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyCredentials {
    /// The username.
    pub username: ProxySecret,
    /// The password.
    pub password: ProxySecret,
}

/// A proxy's sign-in as stored: KMS ciphertext bound to the proxy's id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptedProxyCredentials {
    /// The KMS ciphertext of `username:password`.
    pub ciphertext: Vec<u8>,
    /// The KMS key that encrypted it.
    pub kms_key_id: String,
    /// The scheme that produced it.
    pub encryption_version: i16,
}

/// A proxy as the pool stores it.
#[derive(Clone, PartialEq, Eq)]
pub struct StoredProxy {
    /// Its id.
    pub id: Uuid,
    /// How to talk to it.
    pub scheme: ProxyScheme,
    /// Its host.
    pub host: Host,
    /// Its port.
    pub port: NonZeroU16,
    /// Where its exit IP is.
    pub country: ProxyCountry,
    /// Its sign-in.
    pub credentials: EncryptedProxyCredentials,
    /// When the provider stops serving it, if it said.
    pub expires_at: Option<DateTime<Utc>>,
}

impl std::fmt::Debug for StoredProxy {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StoredProxy")
            .field("id", &self.id)
            .field("scheme", &self.scheme)
            .field("country", &self.country)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

/// A proxy with its generation, which every new lease and every change of
/// sign-in, country or expiry bumps: what a computer, a check or an import
/// names so a later change makes it stale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyAtGeneration {
    /// The proxy.
    pub proxy: StoredProxy,
    /// Its generation.
    pub generation: i64,
}

/// The lease an agent holds after asking, and how long its provider still
/// serves it at the database's clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldLease {
    /// The lease.
    pub lease: ProxyAtGeneration,
    /// How long it may still be used; `None` without a provider expiry.
    pub valid_for: Option<chrono::Duration>,
}

/// One write of an import, conditional on what the import read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportWrite {
    /// A proxy listed as it is: nothing is written, but the import fails if
    /// it moved past `generation` or out of `status`, so the report never
    /// says unchanged of what changed.
    Unchanged {
        /// The proxy.
        proxy_id: Uuid,
        /// The generation the import read.
        generation: i64,
        /// The standing the import read.
        status: ProxyStatus,
    },
    /// A new proxy; loses if one appeared at its address.
    Add(StoredProxy),
    /// A changed sign-in, scheme, country or expiry; loses if the proxy
    /// moved past `generation`.
    Replace {
        /// The proxy as listed now, under its stored id.
        proxy: StoredProxy,
        /// The generation the import read.
        generation: i64,
    },
    /// A bad proxy listed again unchanged; loses if it isn't bad at
    /// `generation` any more.
    Revive {
        /// The proxy.
        proxy_id: Uuid,
        /// The generation the import read.
        generation: i64,
    },
}

/// A proxy's standing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::Display)]
#[strum(serialize_all = "snake_case")]
pub enum ProxyStatus {
    /// May be leased.
    Healthy,
    /// Failed Macro's checks.
    Bad,
    /// Past its provider's expiry.
    Lapsed,
}

/// A proxy already in the pool, as an import finds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExistingProxy {
    /// The proxy and its generation.
    pub current: ProxyAtGeneration,
    /// Its standing.
    pub status: ProxyStatus,
}

/// A proxy read from a provider's list, to import.
#[derive(Clone, PartialEq, Eq)]
pub struct ImportedProxy {
    /// How to talk to it.
    pub scheme: ProxyScheme,
    /// Its host.
    pub host: Host,
    /// Its port.
    pub port: NonZeroU16,
    /// Where its exit IP is.
    pub country: ProxyCountry,
    /// Its sign-in.
    pub credentials: ProxyCredentials,
    /// When the provider stops serving it, if it said.
    pub expires_at: Option<DateTime<Utc>>,
}

impl std::fmt::Debug for ImportedProxy {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ImportedProxy")
            .field("scheme", &self.scheme)
            .field("country", &self.country)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

/// What importing a list did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// New proxies.
    pub added: u32,
    /// Proxies already in the pool whose sign-in, country or expiry changed
    /// (a rotated password); they are healthy again at a new generation.
    pub rotated: u32,
    /// Bad proxies listed again unchanged: healthy again, to be checked.
    pub revived: u32,
    /// Proxies already in the pool, unchanged.
    pub unchanged: u32,
    /// Waiting agents that got a proxy afterwards.
    pub assigned: u32,
}

/// What happened to an agent's browser network, for its Activity.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::Display, strum::EnumString,
)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum BrowserNetworkEventKind {
    /// It leased a proxy: residential from now, exiting in `country`.
    Leased,
    /// It leased another proxy right after losing one (`reason`: its proxy
    /// went bad or lapsed, or it moved to its own country).
    Moved,
    /// Its lease ended (see the reason); it reads again or waits.
    Released,
    /// Its browser runs directly: it got in line with no proxy free (once
    /// per wait), or its computer fell back for a local reason (once per
    /// fallback). It goes back to residential at a quiet point.
    Direct,
    /// Its computer is back on its lease's residential IP after falling back
    /// for its own reason.
    Resumed,
}

/// Why an agent's browser network changed.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::Display, strum::EnumString,
)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum BrowserNetworkEventReason {
    /// The pool had no healthy proxy free.
    NoneFree,
    /// The computer couldn't reach Macro for its network (or its setting was
    /// unreadable), so its browser ran directly.
    Unreachable,
    /// The computer's probe through its proxy failed, so its browser ran
    /// directly.
    ProbeFailed,
    /// The computer's forwarder to its proxy exited, so its browser ran
    /// directly.
    ForwarderExited,
    /// Moved to a proxy in the agent's own country.
    Country,
    /// Its proxy failed Macro's checks.
    Bad,
    /// Its proxy passed the provider's expiry.
    Lapsed,
    /// Its computer stopped renewing while not asleep (crashed, or gone).
    Stale,
    /// Its computer stayed asleep or stopped past
    /// [`PAUSED_GRACE`](super::PAUSED_GRACE).
    PausedGrace,
}

impl From<FallbackReason> for BrowserNetworkEventReason {
    fn from(reason: FallbackReason) -> Self {
        match reason {
            FallbackReason::Unreachable => Self::Unreachable,
            FallbackReason::ProbeFailed => Self::ProbeFailed,
            FallbackReason::ForwarderExited => Self::ForwarderExited,
        }
    }
}

/// One change of an agent's browser network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct BrowserNetworkEvent {
    /// Its id (v7), the cursor's tiebreak.
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub id: Uuid,
    /// When, by the database's clock.
    pub at: DateTime<Utc>,
    /// What.
    pub kind: BrowserNetworkEventKind,
    /// Why, when it says more than the kind.
    pub reason: Option<BrowserNetworkEventReason>,
    /// The exit country, for a lease.
    pub country: Option<ProxyCountry>,
}

/// Where a page of events continues: before this event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct EventCursor {
    /// The last event's time.
    pub at: DateTime<Utc>,
    /// The last event's id.
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub id: Uuid,
}

/// A page of an agent's browser network events, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct BrowserNetworkEvents {
    /// The events.
    pub entries: Vec<BrowserNetworkEvent>,
    /// Where the next page starts, when there may be one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<EventCursor>,
}

/// What a proxy check changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckRecorded {
    /// Passed, or failed fewer than
    /// [`BAD_AFTER_FAILURES`](super::BAD_AFTER_FAILURES) times in a row.
    Counted,
    /// The proxy is bad now; the agent that leased it, if any, lost the
    /// lease and waits for another (or got one at once).
    MarkedBad {
        /// The agent that leased it.
        released: Option<MacroUserIdStr<'static>>,
    },
    /// A bad proxy passed: healthy again at a new generation.
    Revived,
    /// The proxy changed generation (leased again, rotated) or isn't healthy
    /// since the check started: it doesn't count.
    Superseded,
}

/// The pool's counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PoolCounts {
    /// Healthy, unlapsed proxies.
    pub usable: u32,
    /// Of those, leased.
    pub leased: u32,
    /// Bad proxies.
    pub bad: u32,
    /// Proxies past their provider's expiry.
    pub lapsed: u32,
    /// Agents in line for a proxy.
    pub waiting: u32,
    /// Of those, the ones whose computer asked within
    /// [`LEASE_STALE_AFTER`](super::LEASE_STALE_AFTER): browsing directly
    /// now, and served first come first served.
    pub waiting_asking: u32,
}

impl PoolCounts {
    /// Usable proxies nobody leases.
    pub fn free(&self) -> u32 {
        self.usable.saturating_sub(self.leased)
    }
}

/// What one round of the pool did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RoundReport {
    /// Proxies that lapsed.
    pub lapsed: u32,
    /// Leases that ended for want of renewal.
    pub expired: u32,
    /// Proxies checked.
    pub checked: u32,
    /// Proxies that went bad.
    pub marked_bad: u32,
    /// Bad proxies that passed again.
    pub revived: u32,
    /// Waiting agents that got a proxy.
    pub assigned: u32,
    /// Steps or items that failed and were logged; the rest still ran.
    pub errors: u32,
    /// The pool afterwards (zero if counting failed).
    pub counts: PoolCounts,
}
