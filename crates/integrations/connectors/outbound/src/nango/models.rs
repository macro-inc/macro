//! The Nango source's own types: the apps it serves, its validated
//! identifiers, its stored rows and what Nango answers.

use chrono::{DateTime, Utc};
use connectors_core::models::ConnectorId;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use url::Url;

#[cfg(test)]
mod test;

/// One app Nango serves: a provider with an integration in the Nango
/// environment, under the app id Macro knows it by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NangoApp {
    /// The app.
    pub(crate) app: ConnectorId,
    /// The integration a new connection is made under.
    pub(crate) integration_key: IntegrationKey,
    /// The app API's base URL (the provider's proxy base), https.
    pub(crate) api_base: Url,
    /// The display name a new connection gets.
    pub(crate) name: String,
    /// The vendor's logo as Nango lists it for the integration, https only; the catalog
    /// shows it for an app Macro ships no icon for.
    pub(crate) logo: Option<String>,
}

/// One integration in the Nango environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Integration {
    /// Its unique key.
    pub(crate) key: IntegrationKey,
    /// The Nango provider it is for (`slack`, `microsoft-teams`).
    pub(crate) provider: String,
    /// The vendor's logo as Nango lists it for the integration, https only; the catalog
    /// shows it for an app Macro ships no icon for.
    pub(crate) logo: Option<String>,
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

/// Nango providers whose name is not Macro's app id, with the app id
/// (provider, Macro id). A provider missing here is its name with `-` as
/// `_`, or the one Macro id that squashes alike
/// ([`MacroAppIds`](crate::hosted_apps::MacroAppIds)).
pub(crate) const PROVIDER_APPS: &[(&str, &str)] =
    &[("google-mail", "gmail"), ("google-sheet", "google_sheets")];
