//! How an agent teammate's browser reaches the web: through a residential
//! proxy leased to it from Macro's pool (`browser_proxies`), exiting in its
//! country where the pool has one free, or directly from its computer, in
//! plain sight, while the pool has none free.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroizing;

#[cfg(test)]
mod test;

/// A country a residential exit can be in, with the time zone and locale the
/// browser takes there, so the page sees one consistent place.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    strum::EnumString,
    strum::Display,
    strum::EnumIter,
)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "UPPERCASE")]
#[strum(serialize_all = "UPPERCASE")]
pub enum ProxyCountry {
    /// Australia.
    Au,
    /// Brazil.
    Br,
    /// Canada.
    Ca,
    /// Germany.
    De,
    /// Spain.
    Es,
    /// France.
    Fr,
    /// The United Kingdom.
    Gb,
    /// Ireland.
    Ie,
    /// India.
    In,
    /// Italy.
    It,
    /// Japan.
    Jp,
    /// Mexico.
    Mx,
    /// The Netherlands.
    Nl,
    /// Singapore.
    Sg,
    /// The United States, every teammate's country until an admin picks
    /// another.
    #[default]
    Us,
}

impl ProxyCountry {
    /// The IANA time zone the browser runs in: the country's most populous.
    pub fn time_zone(self) -> &'static str {
        match self {
            Self::Au => "Australia/Sydney",
            Self::Br => "America/Sao_Paulo",
            Self::Ca => "America/Toronto",
            Self::De => "Europe/Berlin",
            Self::Es => "Europe/Madrid",
            Self::Fr => "Europe/Paris",
            Self::Gb => "Europe/London",
            Self::Ie => "Europe/Dublin",
            Self::In => "Asia/Kolkata",
            Self::It => "Europe/Rome",
            Self::Jp => "Asia/Tokyo",
            Self::Mx => "America/Mexico_City",
            Self::Nl => "Europe/Amsterdam",
            Self::Sg => "Asia/Singapore",
            Self::Us => "America/New_York",
        }
    }

    /// The BCP 47 locale the browser's interface and `Accept-Language` use.
    pub fn locale(self) -> &'static str {
        match self {
            Self::Au => "en-AU",
            Self::Br => "pt-BR",
            Self::Ca => "en-CA",
            Self::De => "de-DE",
            Self::Es => "es-ES",
            Self::Fr => "fr-FR",
            Self::Gb => "en-GB",
            Self::Ie => "en-IE",
            Self::In => "en-IN",
            Self::It => "it-IT",
            Self::Jp => "ja-JP",
            Self::Mx => "es-MX",
            Self::Nl => "nl-NL",
            Self::Sg => "en-SG",
            Self::Us => "en-US",
        }
    }
}

/// The country an agent's browser should exit in, as a team admin sets it:
/// a preference the pool meets when it has a free proxy there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct BrowserCountry {
    /// Where the exit IP should be.
    pub country: ProxyCountry,
}

/// The protocol the computer's forwarder speaks to the pool.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::EnumString, strum::Display,
)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
pub enum ProxyScheme {
    /// HTTP `CONNECT`, in the clear to the pool.
    Http,
    /// HTTP `CONNECT` over TLS to the pool.
    Https,
    /// SOCKS5 with a username and password; hostnames resolve at the pool.
    Socks5,
}

/// Where a leased proxy is and how to sign in to it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProxyUpstream {
    /// How the forwarder talks to the proxy.
    pub scheme: ProxyScheme,
    /// The proxy's host.
    pub host: String,
    /// The proxy's port.
    pub port: u16,
    /// The username.
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub username: ProxySecret,
    /// The password.
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub password: ProxySecret,
}

impl fmt::Debug for ProxyUpstream {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProxyUpstream")
            .field("scheme", &self.scheme)
            .finish_non_exhaustive()
    }
}

/// A pool credential: zeroized when dropped, redacted in `Debug`, a plain
/// string on the wire (it goes to the agent's computer).
#[derive(Clone, PartialEq, Eq)]
pub struct ProxySecret(Zeroizing<String>);

impl ProxySecret {
    /// Hold `value`.
    pub fn new(value: String) -> Self {
        Self(Zeroizing::new(value))
    }

    /// The plaintext, for the computer's forwarder only.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ProxySecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ProxySecret(<redacted>)")
    }
}

impl Serialize for ProxySecret {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.expose())
    }
}

impl<'de> Deserialize<'de> for ProxySecret {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::new)
    }
}

/// Why an agent's browser runs directly from its computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::Display)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "snake_case")]
pub enum DirectReason {
    /// The pool has no healthy proxy free; the agent waits for one, oldest
    /// first, and moves to it when one frees up or the pool is refilled.
    NoResidentialIp,
}

/// What an agent's computer starts its browser with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum AgentBrowserNetwork {
    /// Through the forwarder to the proxy the agent leases.
    #[serde(rename_all = "camelCase")]
    Residential {
        /// The leased proxy, which the computer names when it renews or
        /// reports it failing.
        #[cfg_attr(feature = "inbound", schema(value_type = String))]
        proxy_id: Uuid,
        /// The lease's generation, which the computer names with the proxy:
        /// a new lease or a new sign-in changes it.
        generation: i64,
        /// Where the exit is: the proxy's country.
        country: ProxyCountry,
        /// The browser's IANA time zone, the country's.
        time_zone: String,
        /// The browser's locale, the country's.
        locale: String,
        /// Where the forwarder connects.
        upstream: ProxyUpstream,
        /// Hosts the browser reaches directly: Macro's own, as the computer
        /// addresses them.
        bypass: Vec<String>,
    },
    /// No proxy: the computer's own address, time zone and `en-US`.
    Direct {
        /// Why.
        reason: DirectReason,
    },
}

/// What a computer's lease renewal found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::Display)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "snake_case")]
pub enum LeaseRenewal {
    /// The agent still leases the proxy and generation it named; renewed.
    Kept,
    /// The agent now leases another proxy, or the same one at another
    /// generation (its own went bad, it moved to its country, one freed up
    /// while it browsed directly, or the sign-in was replaced): read the
    /// network again and restart the browser on it.
    Changed,
    /// The agent leases no proxy: direct until one frees up.
    None,
}

/// The computer's renewal: the proxy and generation it runs on, or none
/// while direct.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct RenewLease {
    /// The proxy the browser runs on, or none.
    #[cfg_attr(feature = "inbound", schema(value_type = Option<String>))]
    pub proxy_id: Option<Uuid>,
    /// The lease generation the browser runs on, or none.
    pub generation: Option<i64>,
}

/// The renewal's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LeaseRenewed {
    /// What the renewal found.
    pub lease: LeaseRenewal,
}

/// The computer's report that its proxy stopped working.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProxyFailed {
    /// The proxy the browser ran on.
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub proxy_id: Uuid,
    /// The lease generation it ran on; a report for an older one is
    /// ignored.
    pub generation: i64,
}

/// The distinct hosts of `addresses`' URL values, sorted.
pub fn bypass_hosts(addresses: &[(&'static str, String)]) -> Vec<String> {
    addresses
        .iter()
        .filter_map(|(_, value)| url::Url::parse(value).ok())
        .filter_map(|url| url.host_str().map(str::to_owned))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}
