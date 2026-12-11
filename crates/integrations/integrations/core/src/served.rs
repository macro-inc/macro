//! Who served a call, and the one record every call leaves.
//!
//! Design principle 2: every call is audited with who served it. A source
//! can't return an answer without a [`ServedBy`] ([`Served`] is what
//! `ApiConnection::call` and `McpConnection::dial` answer, and an
//! [`Upstream`](crate::models::Upstream) carries one), and one gateway
//! records every call through an [`AuditSink`]: the connectors service for
//! API calls, the toolset it builds for in-process MCP tool calls, and the
//! egress proxy for a sandbox's MCP exchanges.
//!
//! A record holds opaque ids only: never an email (a `MacroUserIdStr` is
//! one, so the owner is [`OwnerRef`], its hash), a credential, a body, or a
//! server's URL (some carry a key in the path).

use crate::models::{ConnectorId, ConnectorKey};
use crate::serving::SourceAppId;
use crate::source::SourceId;
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use sha2::{Digest, Sha256};
use std::fmt;
use std::time::Duration;

#[cfg(test)]
mod test;

/// A source's own id for one connection: a grant id, a connection id, a
/// connected account id. Where the source has none of its own (a server
/// added by URL, an account link), a hash of the owner and the server ([`Self::of_user_server`]); a
/// call made with no connection at all, [`Self::unconnected`]. Never an email
/// or a secret.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConnectionRef(String);

/// [`ConnectionRef::unconnected`]: no source id has angle brackets.
const UNCONNECTED: &str = "<unconnected>";

impl ConnectionRef {
    /// The source's own opaque id for the connection.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// No connection: a call a source serves for a user who holds none
    /// there (a server addressed before the app is connected).
    pub fn unconnected() -> Self {
        Self(UNCONNECTED.to_owned())
    }

    /// Whether this is [`Self::unconnected`].
    pub fn is_unconnected(&self) -> bool {
        self.0 == UNCONNECTED
    }

    /// The connection `user` holds to the server at `server`, for a source
    /// that keeps no id of its own: SHA-256 (lowercase hex) of the two, so
    /// neither the email nor the URL is recorded.
    pub fn of_user_server(user: &MacroUserIdStr<'_>, server: &str) -> Self {
        let mut hash = Sha256::new();
        hash.update(user.as_ref().as_bytes());
        hash.update(b"\n");
        hash.update(server.as_bytes());
        Self(format!("{:x}", hash.finalize()))
    }

    /// The id.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ConnectionRef {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Who served a call: the source, its app, the connection, and the vendor's
/// id for the request where its answer names one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServedBy {
    /// The source that served it.
    pub source: SourceId,
    /// The source's id for the app (a server added by URL: its host).
    pub app: SourceAppId,
    /// The source's id for the connection.
    pub connection: ConnectionRef,
    /// The source's id for this request, from its answer, where it sends
    /// one.
    pub upstream_request_id: Option<String>,
}

impl ServedBy {
    /// Served by `source`'s `app` through `connection`, with no request id.
    pub fn new(source: SourceId, app: SourceAppId, connection: ConnectionRef) -> Self {
        Self {
            source,
            app,
            connection,
            upstream_request_id: None,
        }
    }

    /// The same, naming the source's id for the request.
    #[must_use]
    pub fn with_upstream_request_id(mut self, id: Option<String>) -> Self {
        self.upstream_request_id = id;
        self
    }

    /// `value`, served by this.
    pub fn serve<T>(self, value: T) -> Served<T> {
        Served { value, by: self }
    }
}

/// An answer with who served it. A source's operations that reach a vendor
/// answer one, so nothing comes back without a [`ServedBy`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Served<T> {
    /// The answer.
    pub value: T,
    /// Who served it.
    pub by: ServedBy,
}

impl<T> Served<T> {
    /// The answer, still served by the same.
    pub fn map<U>(self, change: impl FnOnce(T) -> U) -> Served<U> {
        Served {
            value: change(self.value),
            by: self.by,
        }
    }
}

/// Shown as its answer (a failure's report), so a span's `err` reads it.
impl<T: fmt::Display> fmt::Display for Served<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.value.fmt(formatter)
    }
}

/// What an API call through a source answers: the response, or the failure,
/// each with who served it, so a failed call is recorded too.
pub type ServedResult<T> = Result<Served<T>, Served<rootcause::Report>>;

/// Who a call is for. There is no default: every handle is obtained with
/// one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Actor {
    /// A person in the app (settings, their own chat).
    User,
    /// An agent session, by id.
    AgentSession(String),
    /// A routine run, by id.
    Routine(String),
    /// An import job.
    Import {
        /// The job's id.
        job: String,
    },
    /// A background sync of one integration.
    Sync {
        /// The integration synced.
        integration: ConnectorId,
    },
}

impl Actor {
    /// The kind, as recorded.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::User => "user",
            Self::AgentSession(_) => "agent_session",
            Self::Routine(_) => "routine",
            Self::Import { .. } => "import_job",
            Self::Sync { .. } => "sync",
        }
    }

    /// The id (a sync's integration), where it has one.
    pub fn id(&self) -> Option<&str> {
        match self {
            Self::AgentSession(id) | Self::Routine(id) | Self::Import { job: id } => Some(id),
            Self::Sync { integration } => Some(integration.as_str()),
            Self::User => None,
        }
    }
}

/// The owner of a connection as recorded: SHA-256 (lowercase hex) of the
/// user id, never the id itself, which is an email. The same digest
/// `agent_credentials::telemetry_id` writes, so the two correlate.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OwnerRef(String);

impl OwnerRef {
    /// `user`, hashed.
    pub fn of(user: &MacroUserIdStr<'_>) -> Self {
        Self(format!("{:x}", Sha256::digest(user.as_ref().as_bytes())))
    }

    /// The hash.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for OwnerRef {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// What a call reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Endpoint {
    /// The app's REST API.
    Api,
    /// The app's MCP server.
    Mcp,
    /// One of several MCP servers a connection covers, by name.
    McpServer(String),
}

impl fmt::Display for Endpoint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Api => formatter.write_str("api"),
            Self::Mcp => formatter.write_str("mcp"),
            Self::McpServer(name) => write!(formatter, "mcp:{name}"),
        }
    }
}

/// How a call ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallStatus {
    /// The upstream answered with this HTTP status.
    Http(u16),
    /// An MCP tool call that succeeded.
    Ok,
    /// An MCP tool call the tool answered with an error.
    ToolError,
    /// The upstream refused it for its rate limit; it did not run.
    RateLimited,
    /// No answer: the call failed on the way, or before an answer was read.
    Failed,
}

impl fmt::Display for CallStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Http(status) => write!(formatter, "{status}"),
            Self::Ok => formatter.write_str("ok"),
            Self::ToolError => formatter.write_str("tool_error"),
            Self::RateLimited => formatter.write_str("rate_limited"),
            Self::Failed => formatter.write_str("failed"),
        }
    }
}

/// Who a call is for and what it reaches, before it is made: what every
/// record through one handle shares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallScope {
    /// The connection's owner.
    pub owner: OwnerRef,
    /// Who made the call.
    pub actor: Actor,
    /// The integration, `None` for a server added by URL (its URL is never
    /// recorded; [`ServedBy::connection`] tells servers apart).
    pub integration: Option<ConnectorId>,
    /// What it reaches.
    pub endpoint: Endpoint,
}

impl CallScope {
    /// The scope of `user`'s calls to `key` at `endpoint`, made by `actor`.
    pub fn new(
        user: &MacroUserIdStr<'_>,
        actor: Actor,
        key: &ConnectorKey,
        endpoint: Endpoint,
    ) -> Self {
        Self {
            owner: OwnerRef::of(user),
            actor,
            integration: match key {
                ConnectorKey::App(app) => Some(app.clone()),
                ConnectorKey::Server(_) => None,
            },
            endpoint,
        }
    }

    /// The record of one call in this scope, ending now.
    pub fn served(
        &self,
        by: ServedBy,
        method: impl Into<String>,
        path: impl Into<String>,
        status: CallStatus,
        duration: Duration,
    ) -> ServedCall {
        ServedCall {
            at: Utc::now(),
            owner: self.owner.clone(),
            actor: self.actor.clone(),
            integration: self.integration.clone(),
            endpoint: self.endpoint.clone(),
            by,
            method: method.into(),
            path: path.into(),
            status,
            duration,
        }
    }
}

/// One call, as the audit records it. No body, no credential, no email, no
/// server URL. The trace id is the sink's to add: [`AuditSink::record`] runs
/// in the call's span.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServedCall {
    /// When it ended.
    pub at: DateTime<Utc>,
    /// The connection's owner.
    pub owner: OwnerRef,
    /// Who made the call.
    pub actor: Actor,
    /// The integration; `None` for a server added by URL.
    pub integration: Option<ConnectorId>,
    /// What it reached.
    pub endpoint: Endpoint,
    /// Who served it.
    pub by: ServedBy,
    /// The HTTP method, or the MCP method (`tools/call`).
    pub method: String,
    /// The API path as a template ([`api_path`]), or the MCP tool's name.
    pub path: String,
    /// How it ended.
    pub status: CallStatus,
    /// How long it took.
    pub duration: Duration,
}

/// Where every call is recorded, once. Called in the call's span, after it
/// ended; never fails the call.
pub trait AuditSink: Send + Sync + 'static {
    /// Record one call.
    fn record(&self, call: ServedCall);
}

/// The path of an API URL as recorded: its first segment (the API's version
/// or area: `v1`, `repos`, `calendar`) and a `{}` for each later segment, so
/// `/repos/<owner>/<repo>/pulls?state=open` is `/repos/{}/{}/{}`. Later
/// segments can name a user, a file or a folder, and the query can carry
/// anything, so neither is recorded; the method, integration and trace say
/// the rest. A first segment holding an email is masked too.
pub fn api_path(url: &str) -> String {
    let Ok(url) = url::Url::parse(url) else {
        return "<unparsed>".to_owned();
    };
    let Some(segments) = url.path_segments() else {
        return "/".to_owned();
    };
    let template: Vec<&str> = segments
        .enumerate()
        .map(|(index, segment)| {
            let email = segment.contains('@') || segment.to_ascii_lowercase().contains("%40");
            if index == 0 && !email { segment } else { "{}" }
        })
        .collect();
    format!("/{}", template.join("/"))
}
