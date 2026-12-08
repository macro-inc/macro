//! The agent's browser network: the residential proxy lease the harness
//! pushes ([`BrowserCommand`]) and what the guest says of it
//! ([`BrowserOutcome`], [`BrowserFallback`]). The lease carries the proxy's
//! sign-in, so its `Debug` never shows the upstream's host or credentials.

use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The most hosts a bypass list holds.
const MAX_BYPASS: usize = 64;
/// The longest host name, bypass entry, time zone or locale.
const MAX_NAME: usize = 253;
/// The longest sign-in part.
const MAX_SECRET: usize = 512;

/// The agent's browser network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "command",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum BrowserCommand {
    /// Browse through this residential proxy until `valid_for_ms` after
    /// receipt. The harness pushes it again before then, which only moves
    /// the deadline while the lease is the same; past it unrenewed, the
    /// browser falls back to direct.
    Lease {
        /// The lease.
        setting: Box<BrowserSetting>,
    },
    /// No residential IP: the browser runs directly from the computer.
    None {},
}

/// A residential lease as the guest runs it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BrowserSetting {
    /// The leased proxy.
    pub proxy_id: Uuid,
    /// The lease's generation: a new lease or a new sign-in changes it.
    pub generation: i64,
    /// Where the exit is, as an ISO 3166-1 alpha-2 code.
    pub country: String,
    /// The browser's IANA time zone, the country's.
    pub time_zone: String,
    /// The browser's BCP 47 locale, the country's.
    pub locale: String,
    /// Hosts the browser reaches directly: Macro's own.
    pub bypass: Vec<String>,
    /// Where the forwarder connects, and how it signs in.
    pub upstream: ProxyUpstream,
    /// Macro's gateway (an http(s) URL): the guest checks the route by
    /// tunnelling to it through the proxy.
    pub probe: String,
    /// How long after receipt the proxy may be used (not a time: a restored
    /// VM's clock can't be trusted).
    pub valid_for_ms: u64,
}

impl BrowserSetting {
    /// Whether every field is one the guest can use as it is: names of
    /// their shape, a host and port, an http(s) probe and some validity.
    pub fn well_formed(&self) -> bool {
        let country =
            self.country.len() == 2 && self.country.bytes().all(|b| b.is_ascii_alphabetic());
        let time_zone = bounded(&self.time_zone)
            && self.time_zone.split('/').all(|part| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'+' | b'-'))
            });
        let mut locale_parts = self.locale.split('-');
        let locale = bounded(&self.locale)
            && locale_parts.next().is_some_and(|language| {
                (2..=3).contains(&language.len())
                    && language.bytes().all(|b| b.is_ascii_alphabetic())
            })
            && locale_parts.all(|part| {
                (2..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
            });
        let bypass = self.bypass.len() <= MAX_BYPASS
            && self.bypass.iter().all(|host| {
                bounded(host)
                    && host.bytes().all(|b| {
                        b.is_ascii_alphanumeric()
                            || matches!(
                                b,
                                b'.' | b'*' | b':' | b'_' | b'<' | b'>' | b'[' | b']' | b'-'
                            )
                    })
            });
        country
            && time_zone
            && locale
            && bypass
            && self.generation >= 0
            && self.upstream.well_formed()
            && self.probe_target().is_some()
            && self.valid_for_ms > 0
    }

    /// The probe's `host` and `port` (the scheme's when the URL has none).
    pub fn probe_target(&self) -> Option<(String, u16)> {
        let url = url::Url::parse(&self.probe).ok()?;
        if !matches!(url.scheme(), "http" | "https") {
            return None;
        }
        let host = url.host_str()?.to_owned();
        Some((host, url.port_or_known_default()?))
    }

    /// Whether `other` is the same lease, whatever its validity: a renewal.
    pub fn same_lease(&self, other: &Self) -> bool {
        Self {
            valid_for_ms: other.valid_for_ms,
            ..self.clone()
        } == *other
    }
}

/// A non-empty, bounded name.
fn bounded(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_NAME
}

/// The protocol the forwarder speaks to the proxy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::IntoStaticStr)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
pub enum ProxyScheme {
    /// HTTP `CONNECT`, in the clear to the proxy.
    Http,
    /// HTTP `CONNECT` over TLS to the proxy.
    Https,
    /// SOCKS5 with a username and password.
    Socks5,
}

/// Where a leased proxy is and how to sign in to it. Its `Debug` shows only
/// the scheme.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProxyUpstream {
    /// How the forwarder talks to the proxy.
    pub scheme: ProxyScheme,
    /// The proxy's host: a domain name or an IPv4 address.
    pub host: String,
    /// The proxy's port.
    pub port: u16,
    /// The username.
    pub username: String,
    /// The password.
    pub password: String,
}

impl ProxyUpstream {
    fn well_formed(&self) -> bool {
        bounded(&self.host)
            && self
                .host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
            && self.port != 0
            && [&self.username, &self.password]
                .iter()
                .all(|part| part.len() <= MAX_SECRET && !part.contains(['\n', '\r', '\0']))
    }
}

impl fmt::Debug for ProxyUpstream {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProxyUpstream")
            .field("scheme", &self.scheme)
            .finish_non_exhaustive()
    }
}

/// How a browser command ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum BrowserOutcome {
    /// The browser runs through the lease: its forwarder is up and the
    /// route to the gateway answers.
    Residential {},
    /// The lease is held but the browser runs directly, for this fallback.
    Fallback {
        /// Which, and why.
        fallback: BrowserFallback,
    },
    /// No lease: the browser runs directly.
    Direct {},
    /// The setting can't be used: nothing changed.
    Malformed {},
    /// The forwarder's configuration or the browser's network file could
    /// not be written. Sending it again may help.
    Failed {},
}

/// A fallback to direct from a held lease, as the guest reports it while it
/// lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BrowserFallback {
    /// Why.
    pub reason: FallbackReason,
    /// Its id, made by the guest when it fell back, kept while it lasts.
    pub id: Uuid,
    /// The proxy it fell back from.
    pub proxy_id: Uuid,
    /// That lease's generation.
    pub generation: i64,
}

/// Why the browser runs directly though it holds a lease.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::EnumIter, strum::IntoStaticStr,
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum FallbackReason {
    /// The lease ran out before the harness renewed it.
    Unreachable,
    /// The route through the proxy to the gateway failed.
    ProbeFailed,
    /// The forwarder to the proxy exited or never came up.
    ForwarderExited,
}
