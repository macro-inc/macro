//! How an agent teammate's browser reaches the web: directly from its
//! computer, or through a residential proxy pool in a country the team admin
//! picks. The pool is one URL template, a secret of the service that delivers
//! the setting to the computer; each agent fills it with its own sticky
//! session, so it keeps one exit IP.

use std::collections::BTreeSet;
use std::fmt;

use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

#[cfg(test)]
mod test;

/// Where the pool URL template takes the agent's sticky session id.
pub const SESSION_PLACEHOLDER: &str = "{session}";
/// Where the template takes the country in lowercase (`us`).
pub const COUNTRY_PLACEHOLDER: &str = "{country}";
/// Where the template takes the country in uppercase (`US`).
pub const UPPERCASE_COUNTRY_PLACEHOLDER: &str = "{COUNTRY}";

/// Hex digits of the sticky session id: 8 fits every provider's session
/// username field (one common format takes exactly 8 characters).
const SESSION_DIGITS: usize = 8;

/// A country a residential exit can be in, with the time zone and locale the
/// browser takes there, so the page sees one consistent place.
#[derive(
    Debug,
    Clone,
    Copy,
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
    /// The United States.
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

/// How an agent's browser reaches the web, as a team admin sets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BrowserNetwork {
    /// From the computer's own address.
    #[default]
    Direct,
    /// Through the residential pool, exiting in `country`.
    Residential {
        /// Where the exit IP is, and the browser's time zone and locale.
        country: ProxyCountry,
    },
}

impl BrowserNetwork {
    /// The stored form: the residential country, or none for direct.
    pub fn country(self) -> Option<ProxyCountry> {
        match self {
            Self::Direct => None,
            Self::Residential { country } => Some(country),
        }
    }

    /// From [`Self::country`].
    pub fn from_country(country: Option<ProxyCountry>) -> Self {
        match country {
            None => Self::Direct,
            Some(country) => Self::Residential { country },
        }
    }

    /// `direct` or `residential`, for spans.
    pub fn kind(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Residential { .. } => "residential",
        }
    }
}

/// An agent's browser network for a team admin: the setting, and whether
/// this deployment has a pool to offer residential at all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct BrowserNetworkSetting {
    /// The agent's setting.
    pub network: BrowserNetwork,
    /// Whether a residential pool is configured; without one only direct
    /// can be set.
    pub residential_available: bool,
}

/// The protocol the computer's forwarder speaks to the pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::EnumString)]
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

/// A pool URL template that can't be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProxyPoolTemplateError {
    /// The template doesn't put the session id anywhere, so every agent
    /// would share exits.
    #[error("the pool URL template must contain {SESSION_PLACEHOLDER}")]
    NoSession,
    /// The template doesn't put the country anywhere, so the exit's country
    /// wouldn't follow the setting (only the browser's time zone would).
    #[error(
        "the pool URL template must contain {COUNTRY_PLACEHOLDER} or {UPPERCASE_COUNTRY_PLACEHOLDER}"
    )]
    NoCountry,
    /// A placeholder is outside the username and password, so real sessions
    /// or countries would change the pool's address or fail to fill.
    #[error("the pool URL template must put its placeholders in the username or password")]
    Placement,
    /// With the placeholders filled it is not a URL.
    #[error("the pool URL template is not a URL")]
    NotUrl,
    /// Not `http`, `https`, `socks5` or `socks5h`.
    #[error("the pool URL must be http, https, socks5 or socks5h")]
    Scheme,
    /// No host, port, username or password, or a path, query or fragment.
    #[error("the pool URL must be scheme://username:password@host:port and nothing more")]
    Shape,
}

/// The residential pool: a URL such as
/// `http://user-zone-res-country-{country}-session-{session}:pass@host:port`.
/// Its credentials are secret, so its `Debug` says nothing of it.
#[derive(Clone, PartialEq, Eq)]
pub struct ProxyPoolTemplate(Zeroizing<String>);

impl fmt::Debug for ProxyPoolTemplate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ProxyPoolTemplate(<redacted>)")
    }
}

impl ProxyPoolTemplate {
    /// Check `template` by filling it as agents would be.
    pub fn parse(template: &str) -> Result<Self, ProxyPoolTemplateError> {
        if !template.contains(SESSION_PLACEHOLDER) {
            return Err(ProxyPoolTemplateError::NoSession);
        }
        if !template.contains(COUNTRY_PLACEHOLDER)
            && !template.contains(UPPERCASE_COUNTRY_PLACEHOLDER)
        {
            return Err(ProxyPoolTemplateError::NoCountry);
        }
        let pool = Self(Zeroizing::new(template.trim().to_owned()));

        // Sessions with letters and with only digits, as real ones have, and
        // two countries must each fill, changing only the credentials: a
        // placeholder in the host or port would fail or misroute real agents.
        let letters = ProxySession("abcdef01".to_owned());
        let digits = ProxySession("98765432".to_owned());
        let first = pool.fill(&letters, ProxyCountry::Us)?;
        for other in [
            pool.fill(&digits, ProxyCountry::Us)?,
            pool.fill(&letters, ProxyCountry::De)?,
        ] {
            let same_address = other.scheme == first.scheme
                && other.host == first.host
                && other.port == first.port;
            let same_credentials =
                other.username == first.username && other.password == first.password;
            if !same_address || same_credentials {
                return Err(ProxyPoolTemplateError::Placement);
            }
        }
        Ok(pool)
    }

    /// The pool for one agent's session, exiting in `country`.
    pub fn fill(
        &self,
        session: &ProxySession,
        country: ProxyCountry,
    ) -> Result<ProxyUpstream, ProxyPoolTemplateError> {
        let code = country.to_string();
        let filled = Zeroizing::new(
            self.0
                .replace(SESSION_PLACEHOLDER, &session.0)
                .replace(COUNTRY_PLACEHOLDER, &code.to_ascii_lowercase())
                .replace(UPPERCASE_COUNTRY_PLACEHOLDER, &code),
        );
        let url = url::Url::parse(&filled).map_err(|_| ProxyPoolTemplateError::NotUrl)?;

        // socks5h only asks clients to resolve at the proxy, which the
        // forwarder's SOCKS5 always does.
        let scheme = match url.scheme() {
            "socks5h" => ProxyScheme::Socks5,
            other => other
                .parse::<ProxyScheme>()
                .map_err(|_| ProxyPoolTemplateError::Scheme)?,
        };
        let host = url.host_str().ok_or(ProxyPoolTemplateError::Shape)?;
        let port = url
            .port_or_known_default()
            .ok_or(ProxyPoolTemplateError::Shape)?;
        let password = url.password().ok_or(ProxyPoolTemplateError::Shape)?;
        let has_extra =
            !matches!(url.path(), "" | "/") || url.query().is_some() || url.fragment().is_some();
        if url.username().is_empty() || has_extra {
            return Err(ProxyPoolTemplateError::Shape);
        }

        // The URL keeps its userinfo percent-encoded; the forwarder sends it
        // as written.
        let decode = |part: &str| {
            urlencoding::decode(part)
                .map(|decoded| ProxySecret::new(decoded.into_owned()))
                .map_err(|_| ProxyPoolTemplateError::Shape)
        };
        Ok(ProxyUpstream {
            scheme,
            host: host.to_owned(),
            port,
            username: decode(url.username())?,
            password: decode(password)?,
        })
    }
}

/// An agent's sticky session id at the pool: the same agent always gets the
/// same one, so the same exit IP for as long as the pool keeps it. Derived
/// from the agent's id but not reversible to it (the id is an email).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxySession(String);

impl ProxySession {
    /// The session of `agent`.
    pub fn of(agent: &MacroUserIdStr<'_>) -> Self {
        let digest = Sha256::new()
            .chain_update(b"macro-browser-proxy-session\0")
            .chain_update(agent.as_ref().as_bytes())
            .finalize();
        let mut hex = format!("{digest:x}");
        hex.truncate(SESSION_DIGITS);
        Self(hex)
    }

    /// The id the template's `{session}` takes.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The pool, filled for one agent: where its computer's forwarder connects
/// and with which credentials.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProxyUpstream {
    /// How the forwarder talks to the pool.
    pub scheme: ProxyScheme,
    /// The pool's host.
    pub host: String,
    /// The pool's port.
    pub port: u16,
    /// The username, with the session or country in it as the template
    /// puts them.
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub username: ProxySecret,
    /// The password.
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub password: ProxySecret,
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

impl fmt::Debug for ProxyUpstream {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProxyUpstream")
            .field("scheme", &self.scheme)
            .field("host", &self.host)
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

/// What an agent's computer starts its browser with: the agent's own view
/// of its setting, with the pool filled in for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AgentBrowserNetwork {
    /// No proxy, no forwarder.
    Direct,
    /// Through the forwarder to the pool.
    #[serde(rename_all = "camelCase")]
    Residential {
        /// Where the exit is.
        country: ProxyCountry,
        /// The browser's IANA time zone.
        time_zone: String,
        /// The browser's locale.
        locale: String,
        /// Where the forwarder connects.
        upstream: ProxyUpstream,
        /// Hosts the browser reaches directly: Macro's own, as the computer
        /// addresses them.
        bypass: Vec<String>,
    },
}

impl AgentBrowserNetwork {
    /// `Residential` for `country` with `pool` filled for `agent`, bypassing
    /// the hosts of `addresses` (the computer's enrollment addresses; values
    /// that aren't URLs are skipped).
    pub fn residential(
        pool: &ProxyPoolTemplate,
        agent: &MacroUserIdStr<'_>,
        country: ProxyCountry,
        addresses: &[(&'static str, String)],
    ) -> Result<Self, ProxyPoolTemplateError> {
        let upstream = pool.fill(&ProxySession::of(agent), country)?;
        Ok(Self::Residential {
            country,
            time_zone: country.time_zone().to_owned(),
            locale: country.locale().to_owned(),
            upstream,
            bypass: bypass_hosts(addresses),
        })
    }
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
