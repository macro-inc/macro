//! The Nango source's own types: the allowlist as configured and as used,
//! its validated identifiers, its stored rows and what Nango answers.

use chrono::{DateTime, Utc};
use connectors_core::catalog::NangoPrecedence;
use connectors_core::models::ConnectorId;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use serde::Deserialize;
use std::collections::BTreeMap;
use url::Url;

#[cfg(test)]
mod test;

/// One allowlisted app as configured (`NANGO_APPS`, or [`default_apps`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NangoAppSettings {
    /// The app.
    pub app: ConnectorId,
    /// The Nango integration's unique key (its "provider config key").
    pub integration_key: String,
    /// The app API's base URL as Nango's provider proxies it
    /// (`proxy.base_url`): API calls under it go through Nango's proxy,
    /// anything else is refused.
    pub api_base: Url,
    /// Whether Nango counts over the connector for this app.
    pub precedence: NangoPrecedence,
}

/// The allowlist when `NANGO_APPS` is unset: Slack and HubSpot over the
/// connector (its OAuth apps for them are not approved yet), Microsoft Teams
/// under it (the connector doesn't serve it).
pub fn default_apps() -> Vec<NangoAppSettings> {
    let entry = |app: &str, key: &str, api_base: &str, precedence| {
        Some(NangoAppSettings {
            app: ConnectorId::parse(app).ok()?,
            integration_key: key.to_owned(),
            api_base: Url::parse(api_base).ok()?,
            precedence,
        })
    };

    [
        entry(
            "slack",
            "slack",
            "https://slack.com/api",
            NangoPrecedence::OverConnector,
        ),
        entry(
            "hubspot",
            "hubspot",
            "https://api.hubapi.com",
            NangoPrecedence::OverConnector,
        ),
        entry(
            "microsoft_teams",
            "microsoft-teams",
            "https://graph.microsoft.com",
            NangoPrecedence::UnderConnector,
        ),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// One `NANGO_APPS` entry, as the JSON spells it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AppEntry {
    integration_key: String,
    api_base: Url,
    precedence: NangoPrecedence,
}

/// The allowlist from `NANGO_APPS`: a JSON object from app slug to
/// `{integration_key, api_base, precedence}`. Anything malformed is an
/// error, so a bad value stops startup instead of silently dropping an app.
pub fn parse_apps(json: &str) -> Result<Vec<NangoAppSettings>, Report> {
    let entries: BTreeMap<String, AppEntry> = serde_json::from_str(json)
        .map_err(|error| rootcause::report!("NANGO_APPS is not valid JSON: {error}"))?;

    let mut apps = Vec::with_capacity(entries.len());
    for (slug, entry) in entries {
        let app = ConnectorId::parse(&slug).map_err(Report::new)?;
        apps.push(NangoAppSettings {
            app,
            integration_key: entry.integration_key,
            api_base: entry.api_base,
            precedence: entry.precedence,
        });
    }

    Ok(apps)
}

/// One allowlisted app, validated, with the name its connections get.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NangoApp {
    /// The app.
    pub(crate) app: ConnectorId,
    /// The integration a new connection is made under.
    pub(crate) integration_key: IntegrationKey,
    /// The app API's base URL, https.
    pub(crate) api_base: Url,
    /// The display name a new connection gets.
    pub(crate) name: String,
}

impl NangoApp {
    /// `settings` validated: an integration key Nango could have issued and
    /// an https API base.
    pub(crate) fn new(settings: &NangoAppSettings, name: String) -> Result<Self, Report> {
        if settings.api_base.scheme() != "https" {
            return Err(rootcause::report!(
                "the Nango API base for {} is not https",
                settings.app
            ));
        }

        Ok(Self {
            app: settings.app.clone(),
            integration_key: IntegrationKey::parse(&settings.integration_key)?,
            api_base: settings.api_base.clone(),
            name,
        })
    }
}

/// A Nango integration's unique key ("provider config key"):
/// `[a-z0-9_-]+`, so it is safe in a header and a query.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct IntegrationKey(String);

impl IntegrationKey {
    /// `key`, if Nango could have issued it.
    pub(crate) fn parse(key: &str) -> Result<Self, Report> {
        let valid = !key.is_empty()
            && key.chars().all(|character| {
                character.is_ascii_lowercase()
                    || character.is_ascii_digit()
                    || character == '_'
                    || character == '-'
            });
        if !valid {
            return Err(rootcause::report!("{key:?} is not a Nango integration key"));
        }

        Ok(Self(key.to_owned()))
    }

    /// The key.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// A Nango connection id: non-empty visible ASCII with no `/`, `?`, `#` or
/// `%`, so it is safe in a header and, escaped as a path segment, can only
/// ever be that one segment.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NangoConnectionId(String);

impl NangoConnectionId {
    /// `id`, if it can be a Nango connection id.
    pub(crate) fn parse(id: &str) -> Result<Self, Report> {
        let valid = !id.is_empty()
            && id.chars().all(|character| {
                character.is_ascii_graphic() && !matches!(character, '/' | '?' | '#' | '%')
            });
        if !valid {
            return Err(rootcause::report!("not a Nango connection id"));
        }

        Ok(Self(id.to_owned()))
    }

    /// The id.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// One `nango_connections` row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NangoRow {
    /// The user holding it.
    pub(crate) user: MacroUserIdStr<'static>,
    /// The app's slug.
    pub(crate) app_slug: String,
    /// The display name.
    pub(crate) server_name: String,
    /// The integration it was made under.
    pub(crate) integration_key: String,
    /// Nango's connection id.
    pub(crate) connection_id: String,
    /// Whether the user has it turned on.
    pub(crate) enabled: bool,
}

/// A short-lived token that opens Nango's Connect UI.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ConnectSession {
    /// The token.
    pub(crate) token: String,
    /// RFC 3339 expiry.
    pub(crate) expires_at: String,
    /// Nango's hosted page for the same flow.
    pub(crate) connect_link: Url,
}

impl std::fmt::Debug for ConnectSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ConnectSession")
            .field("token", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

/// One connection Nango lists for a user and app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ListedConnection {
    /// Nango's connection id.
    pub(crate) connection_id: String,
    /// The integration it was made under.
    pub(crate) provider_config_key: String,
    /// When it was made.
    pub(crate) created: DateTime<Utc>,
}

/// A Nango agent session: an MCP server pinned to one connection.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct AgentSession {
    /// The session's id, to end it.
    pub(crate) session_id: String,
    /// The bearer its MCP server takes.
    pub(crate) session_token: String,
    /// Its MCP server (Streamable HTTP).
    pub(crate) mcp_url: Url,
    /// When it stops working.
    pub(crate) expires_at: DateTime<Utc>,
}

impl std::fmt::Debug for AgentSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AgentSession")
            .field("session_id", &self.session_id)
            .field("session_token", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}
