//! The Composio source's own types: the apps it serves, its validated
//! identifiers, its stored rows and what Composio answers.

use chrono::{DateTime, Utc};
use integrations_core::models::ConnectorId;
use integrations_core::ports::GrantState;
use integrations_core::serving::Icon;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use serde::Deserialize;
use url::Url;

#[cfg(test)]
mod test;

/// One app Composio serves: a toolkit with an enabled auth config in the
/// project, under the app id Macro knows it by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposioApp {
    /// The app.
    pub app: ConnectorId,
    /// The auth config a new connection is made under.
    pub auth_config_id: ComposioId,
    /// The toolkit its tools come from.
    pub toolkit: ComposioId,
    /// The display name a new connection gets.
    pub name: String,
    /// Its icon: the app's icon Macro ships, else the toolkit's logo from
    /// Composio, else a monogram of its name.
    pub icon: Icon,
}

/// One enabled auth config in the Composio project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthConfig {
    /// Its id (`ac_...`).
    pub id: ComposioId,
    /// The toolkit it is for.
    pub toolkit: ComposioId,
    /// The vendor's logo as Composio lists it for the toolkit, https only; the catalog
    /// shows it for an app Macro ships no icon for.
    pub logo: Option<String>,
}

/// A Composio identifier (an auth config id `ac_...`, a connected account id
/// `ca_...`, a toolkit slug, a tool router session id `trs_...`): non-empty
/// ASCII letters, digits, `_` and `-`, so it is safe in a header, a query
/// and as one path segment.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ComposioId(String);

impl ComposioId {
    /// `id`, if Composio could have issued it.
    pub fn parse(id: &str) -> Result<Self, Report> {
        let valid = !id.is_empty()
            && id.len() <= 128
            && id.chars().all(|character| {
                character.is_ascii_alphanumeric() || character == '_' || character == '-'
            });
        if !valid {
            return Err(rootcause::report!("{id:?} is not a Composio id"));
        }

        Ok(Self(id.to_owned()))
    }

    /// The id.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The user id Composio knows a Macro user by in one Macro environment:
/// local stacks and hosted dev may share a Composio project, and completing
/// a connect deletes the user's other accounts it lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposioUserId(String);

impl ComposioUserId {
    /// `user` in `environment` (`local`, `dev`, `prod`).
    pub fn new(environment: &str, user: &MacroUserIdStr<'static>) -> Self {
        Self(format!("{environment}:{}", user.as_ref()))
    }

    /// The id.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A connected account's status at Composio.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AccountStatus {
    /// The connect flow is being set up.
    Initializing,
    /// The connect flow is waiting for the user.
    Initiated,
    /// Usable.
    Active,
    /// The connect flow, or a refresh, failed.
    Failed,
    /// The grant, or an abandoned connect flow, expired.
    Expired,
    /// Turned off; it can't execute tools.
    Inactive,
    /// Its grant was revoked.
    Revoked,
    /// A status this code doesn't know yet.
    #[serde(other)]
    Unknown,
}

impl AccountStatus {
    /// What the status says about a stored connection's grant. An account
    /// still connecting, or in a status this code doesn't know, is taken as
    /// working: a call through it finds out.
    pub fn grant(self) -> GrantState {
        match self {
            Self::Active | Self::Initializing | Self::Initiated | Self::Unknown => {
                GrantState::Working
            }
            Self::Failed | Self::Expired | Self::Inactive | Self::Revoked => GrantState::Dead,
        }
    }
}

/// One `composio_connections` row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposioRow {
    /// The user holding it.
    pub user: MacroUserIdStr<'static>,
    /// The app's slug.
    pub app_slug: String,
    /// The integration it is to, as the table records it (read, never
    /// written: the table's trigger sets it from the slug). `None` for a
    /// row being written.
    pub integration_id: Option<String>,
    /// The display name.
    pub server_name: String,
    /// The auth config it was made under.
    pub auth_config_id: String,
    /// Composio's connected account id.
    pub connected_account_id: String,
    /// Whether the user has it turned on.
    pub enabled: bool,
}

/// Composio's hosted connect page for one user and auth config.
#[derive(Clone, PartialEq, Eq)]
pub struct ConnectLink {
    /// The page; it carries the link token.
    pub redirect_url: Url,
    /// RFC 3339 expiry.
    pub expires_at: String,
    /// The account the link connects, as Composio made it for the link.
    pub connected_account_id: Option<ComposioId>,
}

impl std::fmt::Debug for ConnectLink {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ConnectLink")
            .field("redirect_url", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .field("connected_account_id", &self.connected_account_id)
            .finish()
    }
}

/// One connected account Composio lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedAccount {
    /// Its id.
    pub id: String,
    /// The auth config it was made under.
    pub auth_config_id: String,
    /// Its status.
    pub status: AccountStatus,
    /// When it was made.
    pub created_at: DateTime<Utc>,
}

/// A Composio tool router session: an MCP server serving one toolkit
/// through one connected account. Its URL takes the project's API key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolSession {
    /// The session's id, to end it.
    pub session_id: String,
    /// Its MCP server (Streamable HTTP).
    pub mcp_url: Url,
}

/// Composio toolkits whose slug is not Macro's app id, with the app id
/// (vendor slug, Macro id). A slug missing here that squashes to one Macro
/// id is matched anyway ([`MacroAppIds`](integrations_outbound::hosted_apps::MacroAppIds)).
pub const TOOLKIT_APPS: &[(&str, &str)] = &[
    ("googledrive", "google_drive"),
    ("googlecalendar", "google_calendar"),
    ("googlesheets", "google_sheets"),
    ("googledocs", "google_docs"),
    ("googlemeet", "google_meet"),
    ("metaads", "meta_ads"),
    // Composio serves Slack as its bot toolkit: the connection acts as the
    // workspace's bot, not as the user.
    ("slackbot", "slack"),
];
