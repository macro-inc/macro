//! The connector service: the core's pipelines behind every inbound port.
//!
//! - `call`: `Proxy::call`, the call pipeline (load → route → fresh → sign →
//!   send → classify → audit).
//! - `connect`: `Connect` and `HostedFlow`, the connect pipeline (session →
//!   screens → identify → store → report).
//! - `lifecycle`: `Connections` (list, get, disconnect with revoke).
//! - `housekeeping`: `Housekeeping` (refresh due tokens, expire sessions).
//! - `refresh`: the single-flight refresh `call` and `housekeeping` share, and
//!   what a revoked grant does to its connection.
//! - `metadata`: the Client ID Metadata Document per public host.
//! - `limits`: the proxy's per-user and per-connection rate limits.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use url::Url;

use crate::model::{ConnectionId, ProviderId};
use crate::ports::outbound::{
    Audit, ClientRegistry, Clock, ConnectionRepo, Events, Ids, RefreshLock, Secrets, SessionRepo,
    Transport, Vault,
};
use crate::provider::Catalog;

pub use limits::{RateLimit, RateLimits};

mod call;
mod connect;
mod housekeeping;
mod lifecycle;
mod limits;
mod metadata;
mod refresh;
#[cfg(test)]
mod test;
#[cfg(test)]
mod testing;

/// The service's OAuth callback path, under a public origin.
pub const CALLBACK_PATH: &str = "/v1/oauth/callback";
/// The Client ID Metadata Document's path, under a public origin.
pub const CLIENT_METADATA_PATH: &str = "/v1/oauth/client-metadata.json";
/// Where partitioned CIMD documents live: `{this}/{partition}/client-metadata.json`.
pub const CLIENT_PARTITIONS_PATH: &str = "/v1/oauth/clients";
/// The hosted connect page's path prefix: `/connect/{session}`.
pub const HOSTED_PAGE_PATH: &str = "/connect";
/// The service's own page for an install started from a vendor's
/// marketplace listing (a callback with a `code` and no `state`).
pub const INSTALLED_PATH: &str = "/installed";
/// The query parameter Macro's callback gets the session ID in.
pub const SESSION_PARAM: &str = "session";

/// Every outbound port the service drives. `MacroTokens` is the edge's, not the core's.
#[derive(Clone)]
pub struct Ports {
    pub http: Arc<dyn Transport>,
    pub connections: Arc<dyn ConnectionRepo>,
    pub sessions: Arc<dyn SessionRepo>,
    pub vault: Arc<dyn Vault>,
    pub secrets: Arc<dyn Secrets>,
    pub clients: Arc<dyn ClientRegistry>,
    pub refresh_lock: Arc<dyn RefreshLock>,
    pub events: Arc<dyn Events>,
    pub audit: Arc<dyn Audit>,
    pub clock: Arc<dyn Clock>,
    pub ids: Arc<dyn Ids>,
}

/// One deployment's settings.
#[derive(Clone, Debug)]
pub struct ServiceConfig {
    /// The service's public origin, e.g. `https://connect.macro.com`. The hosted
    /// page (`/connect/{session}`, unless `hosted_origin` is set), the OAuth
    /// callback (`/v1/oauth/callback`) and the Client ID Metadata Document
    /// (`/v1/oauth/client-metadata.json`) live under it; vendors hold those
    /// URLs byte for byte.
    pub public_origin: Url,
    /// Where `Connect::begin` sends the browser for the hosted page
    /// (`{this}/connect/{session}`) instead of the public origin. For local
    /// testing against real vendors: the public origin is then dev's
    /// registered host (vendors are sent its callback, and dev forwards the
    /// callback here), while the page itself is served by the local run.
    /// The callback, CIMD client ID and documents keep the public and alias
    /// origins. Dev's deployment sets it too (served on `connector.dev.macro.com`
    /// behind dev's forward). `None` (prod): the public origin.
    pub hosted_origin: Option<Url>,
    /// Other public hosts the same deployment answers on. Dev serves both
    /// `connect.dev.macro.com` and the legacy `connect-dev.macro.com`, and
    /// some vendors hold the legacy callback.
    pub alias_origins: Vec<AliasOrigin>,
    /// Origins `ConnectOptions::callback_url` may use: Macro's web app.
    pub callback_origins: Vec<Url>,
    /// How long a connect session stays usable.
    pub session_ttl_secs: u64,
    /// A token expiring within this is refreshed before the call.
    pub refresh_early_secs: u64,
    /// Partitioned CIMD clients this deployment serves documents for, at
    /// `/v1/oauth/clients/{partition}/client-metadata.json`: Macro Connect's
    /// client per customer at apps where a new consent ends the vendor
    /// user's older grants to the same client. 32 lowercase hex digits each.
    pub cimd_partitions: Vec<String>,
    /// `Proxy::call`'s rate limits, per user and per connection.
    pub rate_limits: RateLimits,
}

/// Another public host of the same deployment.
#[derive(Clone, Debug)]
pub struct AliasOrigin {
    /// e.g. `https://connect-dev.macro.com`.
    pub origin: Url,
    /// Providers whose registered OAuth callback (`redirect_uri`) is
    /// `{origin}/v1/oauth/callback` instead of the public origin's (dev's
    /// slack and dialpad).
    pub callback_for: Vec<ProviderId>,
}

impl ServiceConfig {
    /// One public origin, no aliases; ten-minute sessions; refresh two minutes
    /// early; the default rate limits.
    pub fn new(public_origin: Url, callback_origins: Vec<Url>) -> Self {
        ServiceConfig {
            public_origin,
            hosted_origin: None,
            alias_origins: Vec::new(),
            callback_origins,
            session_ttl_secs: 600,
            refresh_early_secs: 120,
            cimd_partitions: Vec::new(),
            rate_limits: RateLimits::default(),
        }
    }
}

/// The core. Implements every inbound port over the outbound ports and a catalog.
pub struct ConnectorService {
    ports: Ports,
    catalog: Arc<dyn Catalog>,
    config: ServiceConfig,
    /// Connections the refresh sweep couldn't refresh, and when it tries
    /// each again (`housekeeping`). Per instance and in memory: losing it
    /// on a restart only means one early retry.
    backoff: Mutex<HashMap<ConnectionId, housekeeping::Backoff>>,
    /// The proxy's rate limits (`limits`), per instance.
    limiter: limits::Limiter,
}

impl ConnectorService {
    pub fn new(ports: Ports, catalog: Arc<dyn Catalog>, config: ServiceConfig) -> Self {
        ConnectorService {
            ports,
            catalog,
            limiter: limits::Limiter::new(config.rate_limits),
            config,
            backoff: Mutex::default(),
        }
    }
}

/// `origin` as `scheme://host[:port]`, without a trailing slash.
fn origin_text(origin: &Url) -> String {
    origin.origin().ascii_serialization()
}

/// An error's kind, for logs and span fields: never its message, which can
/// quote a provider's answer or what a user typed.
fn error_kind(e: &crate::model::Error) -> &'static str {
    use crate::model::Error;
    match e {
        Error::NotFound => "not_found",
        Error::NeedsReauth(_) => "needs_reauth",
        Error::MissingScope { .. } => "missing_scope",
        Error::RateLimited { .. } => "rate_limited",
        Error::Invalid(_) => "invalid",
        Error::Unavailable => "unavailable",
    }
}
