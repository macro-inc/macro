//! Adding custom MCP servers to a user's connections.
//!
//! The settings dialog and the `ConnectMcpServer` AI tool both add servers
//! through here, so a server added either way is the same row.

use integrations_core::models::StaticServerAuth;
use integrations_outbound::guarded_http::is_public;
use integrations_outbound::mcp_servers::models::{MacroUserIdStr, McpServerRecord};
use integrations_outbound::mcp_servers::store::McpServerStore;
use std::net::IpAddr;
use std::sync::Arc;
use url::{Host, Url};

#[cfg(test)]
mod test;

/// Why a server could not be added.
#[derive(Debug, thiserror::Error)]
pub enum AddServerError {
    /// The URL is not an absolute `http` or `https` URL.
    #[error("`{0}` is not an http(s) URL")]
    InvalidUrl(String),
    /// An agent named a destination it may not add: not `https`, or not on
    /// the public internet.
    #[error("`{0}` is not a public https URL")]
    NonPublicDestination(String),
    /// The server name is empty.
    #[error("the server name is empty")]
    EmptyName,
    /// The store failed.
    #[error(transparent)]
    Store(anyhow::Error),
}

/// Who is adding a server, which decides the destinations allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddedBy {
    /// The user, by URL in settings.
    User,
    /// An agent acting for the user. The backend later connects to the URL,
    /// so an agent may only add public `https` destinations: a prompt must
    /// not be able to aim Macro at loopback, private or link-local hosts.
    Agent,
}

/// A server added by [`ServerDirectory::add`].
#[derive(Debug)]
pub enum AddedServer {
    /// The user had no server at this URL; it is stored now, without
    /// credentials.
    New(McpServerRecord),
    /// The user already had this URL, so the stored row is left untouched.
    Existing(McpServerRecord),
}

impl AddedServer {
    /// The stored row.
    pub fn record(&self) -> &McpServerRecord {
        match self {
            Self::New(record) | Self::Existing(record) => record,
        }
    }
}

/// A user's custom MCP servers.
pub struct ServerDirectory<Store> {
    store: Arc<Store>,
}

impl<Store> Clone for ServerDirectory<Store> {
    fn clone(&self) -> Self {
        Self {
            store: self.store.clone(),
        }
    }
}

impl<Store> ServerDirectory<Store>
where
    Store: McpServerStore,
    anyhow::Error: From<Store::Err>,
{
    /// A directory over `store`.
    pub fn new(store: Arc<Store>) -> Self {
        Self { store }
    }

    /// Add `url` to `user_id`'s servers under `server_name`, enabled and
    /// optionally configured with static API-key authentication.
    ///
    /// A URL the user already has is returned as stored when `static_auth` is
    /// `None` so re-adding never wipes an existing grant. When `static_auth`
    /// is provided on an existing server, its credentials and name are updated.
    #[tracing::instrument(skip(self, static_auth, user_id), err)]
    pub async fn add(
        &self,
        user_id: MacroUserIdStr<'static>,
        url: &str,
        server_name: &str,
        added_by: AddedBy,
        static_auth: Option<StaticServerAuth>,
    ) -> Result<AddedServer, AddServerError> {
        let url = url.trim();
        let server_name = server_name.trim();
        let parsed = match Url::parse(url) {
            Ok(parsed) if matches!(parsed.scheme(), "http" | "https") => parsed,
            _ => return Err(AddServerError::InvalidUrl(url.to_owned())),
        };
        if added_by == AddedBy::Agent && !is_public_https(&parsed) {
            return Err(AddServerError::NonPublicDestination(url.to_owned()));
        }
        if server_name.is_empty() {
            return Err(AddServerError::EmptyName);
        }

        if let Some(mut existing) = self
            .store
            .load(&user_id, url)
            .await
            .map_err(|error| AddServerError::Store(error.into()))?
        {
            if let Some(auth) = static_auth {
                existing.server_name = server_name.to_owned();
                existing.static_auth = Some(auth);
                existing.credentials = None;
                existing.enabled = true;
                self.store
                    .save(&existing)
                    .await
                    .map_err(|error| AddServerError::Store(error.into()))?;
            }
            return Ok(AddedServer::Existing(existing));
        }

        let record = McpServerRecord {
            icon_url: None,
            user_id,
            url: url.to_owned(),
            server_name: server_name.to_owned(),
            credentials: None,
            static_auth,
            enabled: true,
        };
        self.store
            .save(&record)
            .await
            .map_err(|error| AddServerError::Store(error.into()))?;
        Ok(AddedServer::New(record))
    }
}

/// Whether `url` is `https` to a host on the public internet.
///
/// Hostnames are judged by name only: `localhost` and `.localhost`,
/// `.local` and `.internal` names are refused, while a public-looking name
/// is not resolved here.
fn is_public_https(url: &Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    match url.host() {
        Some(Host::Domain(domain)) => {
            let domain = domain.trim_end_matches('.').to_ascii_lowercase();
            !(domain == "localhost"
                || domain.ends_with(".localhost")
                || domain.ends_with(".local")
                || domain.ends_with(".internal"))
        }
        Some(Host::Ipv4(address)) => is_public(IpAddr::V4(address)),
        Some(Host::Ipv6(address)) => is_public(IpAddr::V6(address)),
        None => false,
    }
}
