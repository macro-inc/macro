//! The parts a provider is built from. These are interfaces inside the core,
//! not ports: the core's catalog implements them (shared parts and hooks), no
//! adapter does. The core's pipelines only ever talk to providers through them.

use async_trait::async_trait;
use bytes::Bytes;
use std::sync::Arc;
use url::Url;

use crate::model::{
    Account, ConnectTarget, ConnectionConfig, Credential, FlowState, Grant, Input, MacroUserId,
    Provider, ProviderId, Result, Scope, SessionId, Step,
};
use crate::ports::outbound::Transport;

pub struct ConnectContext<'a> {
    pub session: &'a SessionId,
    pub user: &'a MacroUserId,
    pub scopes: &'a [Scope],
    /// The service's own OAuth callback URL (golden-tested: see the URL fixtures).
    pub callback: &'a Url,
    pub http: &'a dyn Transport,
    /// For OAuth `state` and PKCE.
    pub ids: &'a dyn crate::ports::outbound::Ids,
}

pub enum Advance {
    /// Show this; call `advance` again with what comes back.
    Show(Step, FlowState),
    Done(Grant),
}

/// How a provider hands out a credential: a state machine over the hosted
/// page's screens.
#[async_trait]
pub trait ConnectMethod: Send + Sync {
    async fn advance(
        &self,
        ctx: &ConnectContext<'_>,
        state: FlowState,
        input: Input,
    ) -> Result<Advance>;
}

/// Sends a signed request for a connection being set up.
#[async_trait]
pub trait Upstream: Send + Sync {
    async fn send(&self, req: http::Request<Bytes>) -> Result<http::Response<Bytes>>;
}

pub struct Identity {
    pub account: Account,
    /// Config only the API can tell (Atlassian `cloud_id`).
    pub config: ConnectionConfig,
}

/// Whose account a new credential reaches; also proves a typed key works.
#[async_trait]
pub trait Identify: Send + Sync {
    async fn identify(
        &self,
        upstream: &dyn Upstream,
        config: &ConnectionConfig,
    ) -> Result<Identity>;
}

/// Where a connection's requests may go: the host lock.
pub trait Endpoints: Send + Sync {
    /// The URL for `uri`: a path under the base URL, an absolute URL whose
    /// host is in `allowed_hosts` (the base-URL override), or an absolute
    /// https URL on the base URL's own host, taken as that path under the
    /// base. Otherwise `Invalid`.
    fn resolve(&self, config: &ConnectionConfig, uri: &http::Uri) -> Result<Url>;
}

/// Puts the credential on a request.
pub trait Signer: Send + Sync {
    fn sign(
        &self,
        c: &Credential,
        config: &ConnectionConfig,
        req: &mut http::Request<Bytes>,
    ) -> Result<()>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Fine,
    /// Refresh, then retry once.
    Expired,
    Revoked,
    MissingScope(Vec<Scope>),
    RateLimited {
        retry_after_secs: u64,
    },
}

/// Reads a response for auth problems.
pub trait Classify: Send + Sync {
    /// Body bytes this classifier needs for this response; 0 means the head is
    /// enough. The core buffers only if `Content-Length` is within this (max 64 KiB).
    fn peek(&self, _head: &http::response::Parts) -> usize {
        0
    }
    fn classify(&self, head: &http::response::Parts, body: &[u8]) -> Verdict;
}

pub enum Refreshed {
    Fresh(Credential),
    Revoked,
}

/// A new credential from the old one.
#[async_trait]
pub trait Refresher: Send + Sync {
    async fn refresh(
        &self,
        c: &Credential,
        config: &ConnectionConfig,
        http: &dyn Transport,
    ) -> Result<Refreshed>;
}

/// What a revoke came to, short of an error (a provider that refused or
/// couldn't be reached is an `Err`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Revocation {
    /// The provider ended the grant (or said it was already gone).
    Revoked,
    /// Nothing was sent: the provider offers no revocation, the grant is
    /// shared and must outlive the connection, or the credential isn't one
    /// a provider can revoke.
    NotRevocable,
}

/// Ends a grant at the provider.
#[async_trait]
pub trait Revoker: Send + Sync {
    async fn revoke(
        &self,
        c: &Credential,
        config: &ConnectionConfig,
        http: &dyn Transport,
    ) -> Result<Revocation>;
}

/// A provider, ready to use.
pub struct ProviderSpec {
    pub info: Provider,
    pub connect: Box<dyn ConnectMethod>,
    pub identify: Box<dyn Identify>,
    pub endpoints: Box<dyn Endpoints>,
    pub signer: Box<dyn Signer>,
    pub classify: Box<dyn Classify>,
    pub refresher: Option<Box<dyn Refresher>>,
    pub revoker: Option<Box<dyn Revoker>>,
}

/// Builds specs: from definitions for catalog providers, from discovery for MCP
/// servers. The `ProviderId` of an MCP server is derived from its URL.
#[async_trait]
pub trait Catalog: Send + Sync {
    async fn list(&self) -> Result<Vec<Provider>>;
    /// The spec for a stored connection.
    async fn get(&self, id: &ProviderId, config: &ConnectionConfig) -> Result<Arc<ProviderSpec>>;
    /// The spec to start connecting `target`, and the provider ID it will be stored under.
    async fn for_target(&self, target: &ConnectTarget) -> Result<(ProviderId, Arc<ProviderSpec>)>;
}
