//! How an agent teammate's browser reaches the web: through a residential
//! proxy leased to it from Macro's pool (`browser_proxies`), exiting in its
//! country where the pool has one free, or directly from its computer, in
//! plain sight, while the pool has none free.

use std::collections::BTreeSet;
use std::fmt;
use std::num::NonZeroU16;
use std::str::FromStr;

use chrono_tz::Tz;
use isocountry::CountryCode;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroizing;

pub mod key;
#[cfg(test)]
mod test;

/// A country a residential exit can be in: one of the ISO 3166-1 countries
/// Macro buys exits in, with the time zone and language the browser takes
/// there, so the page sees one consistent place. Its string form is the
/// alpha-2 code (`US`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProxyCountry {
    country: CountryCode,
    /// The country's most populous zone.
    time_zone: Tz,
    /// The ISO 639-1 language the browser's interface and
    /// `Accept-Language` use there.
    language: &'static str,
}

impl ProxyCountry {
    /// Australia.
    pub const AU: Self = Self::new(CountryCode::AUS, Tz::Australia__Sydney, "en");
    /// Brazil.
    pub const BR: Self = Self::new(CountryCode::BRA, Tz::America__Sao_Paulo, "pt");
    /// Canada.
    pub const CA: Self = Self::new(CountryCode::CAN, Tz::America__Toronto, "en");
    /// Germany.
    pub const DE: Self = Self::new(CountryCode::DEU, Tz::Europe__Berlin, "de");
    /// Spain.
    pub const ES: Self = Self::new(CountryCode::ESP, Tz::Europe__Madrid, "es");
    /// France.
    pub const FR: Self = Self::new(CountryCode::FRA, Tz::Europe__Paris, "fr");
    /// The United Kingdom.
    pub const GB: Self = Self::new(CountryCode::GBR, Tz::Europe__London, "en");
    /// Ireland.
    pub const IE: Self = Self::new(CountryCode::IRL, Tz::Europe__Dublin, "en");
    /// India.
    pub const IN: Self = Self::new(CountryCode::IND, Tz::Asia__Kolkata, "en");
    /// Italy.
    pub const IT: Self = Self::new(CountryCode::ITA, Tz::Europe__Rome, "it");
    /// Japan.
    pub const JP: Self = Self::new(CountryCode::JPN, Tz::Asia__Tokyo, "ja");
    /// Mexico.
    pub const MX: Self = Self::new(CountryCode::MEX, Tz::America__Mexico_City, "es");
    /// The Netherlands.
    pub const NL: Self = Self::new(CountryCode::NLD, Tz::Europe__Amsterdam, "nl");
    /// Singapore.
    pub const SG: Self = Self::new(CountryCode::SGP, Tz::Asia__Singapore, "en");
    /// The United States, every teammate's country until an admin picks
    /// another.
    pub const US: Self = Self::new(CountryCode::USA, Tz::America__New_York, "en");

    /// Every country a teammate may exit in.
    pub const ALL: [Self; 15] = [
        Self::AU,
        Self::BR,
        Self::CA,
        Self::DE,
        Self::ES,
        Self::FR,
        Self::GB,
        Self::IE,
        Self::IN,
        Self::IT,
        Self::JP,
        Self::MX,
        Self::NL,
        Self::SG,
        Self::US,
    ];

    const fn new(country: CountryCode, time_zone: Tz, language: &'static str) -> Self {
        Self {
            country,
            time_zone,
            language,
        }
    }

    /// The ISO 3166-1 country.
    pub fn country(self) -> CountryCode {
        self.country
    }

    /// The time zone the browser runs in: the country's most populous.
    pub fn time_zone(self) -> Tz {
        self.time_zone
    }

    /// The BCP 47 locale the browser's interface and `Accept-Language` use:
    /// the country's language in the country (`en-US`).
    pub fn locale(self) -> String {
        format!("{}-{}", self.language, self.country.alpha2())
    }
}

impl Default for ProxyCountry {
    fn default() -> Self {
        Self::US
    }
}

impl fmt::Display for ProxyCountry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.country.alpha2())
    }
}

/// Why a string isn't a [`ProxyCountry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProxyCountryError {
    /// Not an upper-case ISO 3166-1 alpha-2 code.
    #[error("not an ISO 3166-1 alpha-2 country code")]
    NotACountry,
    /// A country Macro buys no residential exits in.
    #[error("{} is not a country agent browsers can exit in", .0.alpha2())]
    Unsupported(CountryCode),
}

impl FromStr for ProxyCountry {
    type Err = ProxyCountryError;

    fn from_str(code: &str) -> Result<Self, Self::Err> {
        let country = CountryCode::for_alpha2(code).map_err(|_| ProxyCountryError::NotACountry)?;
        Self::ALL
            .into_iter()
            .find(|supported| supported.country == country)
            .ok_or(ProxyCountryError::Unsupported(country))
    }
}

impl Serialize for ProxyCountry {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.country.alpha2())
    }
}

impl<'de> Deserialize<'de> for ProxyCountry {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let code = String::deserialize(deserializer)?;
        code.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(feature = "inbound")]
impl utoipa::ToSchema for ProxyCountry {
    fn name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("ProxyCountry")
    }
}

/// The alpha-2 codes of [`ProxyCountry::ALL`], so clients get the closed set.
#[cfg(feature = "inbound")]
impl utoipa::PartialSchema for ProxyCountry {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        let schema = utoipa::openapi::schema::ObjectBuilder::new()
            .schema_type(utoipa::openapi::schema::Type::String)
            .description(Some(
                "A country a residential exit can be in: one of the ISO 3166-1 countries\n\
                 Macro buys exits in, as its alpha-2 code.",
            ))
            .enum_values(Some(Self::ALL.map(|supported| supported.country.alpha2())))
            .build();
        utoipa::openapi::RefOr::T(utoipa::openapi::schema::Schema::Object(schema))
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
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub host: Host,
    /// The proxy's port.
    #[cfg_attr(feature = "inbound", schema(value_type = u16))]
    pub port: NonZeroU16,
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

/// A proxy's host: a domain name, IDNA-normalized and lowercase, or an IPv4
/// address, so one endpoint has one spelling.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Host(String);

impl TryFrom<String> for Host {
    type Error = InvalidHost;

    fn try_from(host: String) -> Result<Self, Self::Error> {
        host.parse()
    }
}

impl From<Host> for String {
    fn from(host: Host) -> Self {
        host.0
    }
}

/// A string that isn't a domain name or an IPv4 address. Says nothing of
/// the string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not a proxy host")]
pub struct InvalidHost;

impl Host {
    /// The host, as the forwarder dials it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for Host {
    type Err = InvalidHost;

    fn from_str(host: &str) -> Result<Self, Self::Err> {
        // Unbracketed, so never an IPv6 address: a proxy list's fields are
        // separated by colons.
        match url::Host::parse(host).map_err(|_| InvalidHost)? {
            url::Host::Domain(domain) => Ok(Self(domain)),
            url::Host::Ipv4(address) => Ok(Self(address.to_string())),
            url::Host::Ipv6(_) => Err(InvalidHost),
        }
    }
}

impl fmt::Display for Host {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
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
        #[cfg_attr(feature = "inbound", schema(value_type = String))]
        time_zone: Tz,
        /// The browser's locale, the country's.
        locale: String,
        /// Where the forwarder connects.
        upstream: ProxyUpstream,
        /// Hosts the browser reaches directly: Macro's own, as the computer
        /// addresses them.
        bypass: Vec<String>,
        /// Seconds the proxy may still be used, by its provider's expiry at
        /// Macro's clock; absent when the provider gave none. The computer
        /// stops using it then, whatever the network does.
        #[serde(skip_serializing_if = "Option::is_none")]
        valid_for_seconds: Option<u32>,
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
    /// The fallback the browser is in, if it runs directly though
    /// residential was wanted: its lease (if any) is still named above and
    /// kept.
    #[serde(default)]
    pub fallback: Option<FallbackReport>,
}

/// A fallback to direct, as the computer reports it while it lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct FallbackReport {
    /// Why.
    pub reason: FallbackReason,
    /// Its id, made by the computer when it fell back: recorded once.
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub id: Uuid,
    /// The proxy it fell back from, if it held one.
    #[cfg_attr(feature = "inbound", schema(value_type = Option<String>))]
    pub proxy_id: Option<Uuid>,
    /// That lease's generation.
    pub generation: Option<i64>,
}

/// The renewal's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LeaseRenewed {
    /// What the renewal found.
    pub lease: LeaseRenewal,
    /// For a kept lease, the seconds the proxy may still be used by its
    /// provider's expiry at Macro's clock, if it gave one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid_for_seconds: Option<u32>,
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
    /// How it failed; the browser runs directly meanwhile.
    pub reason: FailureReason,
    /// The id of the fallback it applied for it: recorded once.
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub fallback_id: Uuid,
}

/// How a proxy failed on the computer.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::Display, strum::EnumString,
)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "snake_case")]
pub enum FailureReason {
    /// Its probe through the proxy failed.
    ProbeFailed,
    /// Its forwarder to the proxy exited.
    ForwarderExited,
}

impl From<FailureReason> for FallbackReason {
    fn from(reason: FailureReason) -> Self {
        match reason {
            FailureReason::ProbeFailed => Self::ProbeFailed,
            FailureReason::ForwarderExited => Self::ForwarderExited,
        }
    }
}

/// Why a computer runs its agent's browser directly though residential was
/// wanted, as it tells Macro.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::Display, strum::EnumString,
)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "snake_case")]
pub enum FallbackReason {
    /// It couldn't reach Macro for its network, or its setting was
    /// unreadable.
    Unreachable,
    /// Its probe through the proxy failed.
    ProbeFailed,
    /// Its forwarder to the proxy exited.
    ForwarderExited,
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
