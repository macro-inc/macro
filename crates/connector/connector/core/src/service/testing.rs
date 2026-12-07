//! Small hand-made fakes of every port and a hand-made provider, shared by
//! the service's unit tests. (The full suites live in `connector_testkit`,
//! which this crate can't depend on.)
//!
//! The provider `acme` lives at `https://api.example.com`, with
//! `files.example.com` as its one allowed host. Tokens are `<account>-<n>`
//! and are live only while in [`FakeHttp::live`]; identify names the
//! account before the dash. Its connect method is OAuth-shaped
//! ([`Method::Oauth`]: redirect, then a callback with `code=good`) or a key
//! form ([`Method::KeyForm`]).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bytes::Bytes;
use http_body_util::BodyExt;
use url::Url;

use super::{AliasOrigin, ConnectorService, Ports, ServiceConfig};
use crate::conventions::{ISSUING_CLIENT_KEY, oauth_state};
use crate::model::{
    Account, AccountId, AuditEntry, Body, ClientId, Connection, ConnectionConfig, ConnectionId,
    Credential, Error, Event, Field, FlowState, Grant, Input, MacroUserId, OAuthClient, Provider,
    ProviderId, ProviderKind, ProviderSecrets, Result, Scope, ScopeInfo, Sealed, Secret, SessionId,
    SessionOutcome, Status, Step, StoredConnection, StoredSession,
};
use crate::ports::outbound::{
    Audit, ClientRegistry, Clock, ConnectionRepo, Events, Ids, RefreshLock, Secrets, SessionRepo,
    Transport, Vault,
};
use crate::provider::{
    Advance, Catalog, Classify, ConnectContext, ConnectMethod, Endpoints, Identify, Identity,
    ProviderSpec, Refreshed, Refresher, Revocation, Revoker, Signer, Upstream, Verdict,
};

pub const PROVIDER: &str = "acme";
pub const BASE: &str = "https://api.example.com";
pub const ALLOWED_HOST: &str = "files.example.com";
pub const ORIGIN: &str = "https://connect.example.com";
pub const ALIAS: &str = "https://connect-old.example.com";
pub const WEB: &str = "https://web.example.com";
pub const WEB_CALLBACK: &str = "https://web.example.com/app/done";
pub const T0: u64 = 1_000_000;
pub const TTL: u64 = 3_600;

pub fn user(name: &str) -> MacroUserId {
    macro_user_id::user_id::MacroUserIdStr::try_from_email(&format!("{name}@example.com")).unwrap()
}

pub fn provider() -> ProviderId {
    ProviderId(PROVIDER.into())
}

pub fn token(access: &str, expires_at: Option<u64>) -> Credential {
    Credential::Token {
        access: Secret(access.into()),
        refresh: Some(Secret(format!("refresh-of-{access}"))),
        expires_at,
    }
}

fn access_of(c: &Credential) -> Option<&str> {
    match c {
        Credential::Token { access, .. } => Some(&access.0),
        Credential::Key(key) => Some(&key.0),
        _ => None,
    }
}

// ---------- Transport ----------

/// What the fake vendor saw.
#[derive(Clone, Debug)]
pub struct Seen {
    pub uri: String,
    pub headers: http::HeaderMap,
    pub body: Bytes,
}

/// A vendor: answers 200 with the token as body for a live bearer token,
/// else 401; or the next scripted streamed response.
#[derive(Default)]
pub struct FakeHttp {
    pub live: Mutex<BTreeSet<String>>,
    pub seen: Mutex<Vec<Seen>>,
    pub scripted: Mutex<VecDeque<http::Response<Body>>>,
    /// Status for every answer to a live token (default 200).
    pub status: Mutex<Option<u16>>,
}

impl FakeHttp {
    pub fn make_live(&self, token: &str) {
        self.live.lock().unwrap().insert(token.into());
    }
    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
    pub fn script(&self, res: http::Response<Body>) {
        self.scripted.lock().unwrap().push_back(res);
    }

    fn answer(&self, req: &http::Request<Bytes>) -> http::Response<Bytes> {
        self.seen.lock().unwrap().push(Seen {
            uri: req.uri().to_string(),
            headers: req.headers().clone(),
            body: req.body().clone(),
        });
        let token = req
            .headers()
            .get(http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .unwrap_or_default()
            .to_owned();
        if self.live.lock().unwrap().contains(&token) {
            let status = self.status.lock().unwrap().unwrap_or(200);
            http::Response::builder()
                .status(status)
                .header(http::header::CONTENT_LENGTH, token.len())
                .body(Bytes::from(token))
                .unwrap()
        } else {
            http::Response::builder()
                .status(401)
                .body(Bytes::new())
                .unwrap()
        }
    }
}

#[async_trait]
impl Transport for FakeHttp {
    async fn send(&self, req: http::Request<Bytes>) -> Result<http::Response<Bytes>> {
        Ok(self.answer(&req))
    }
    async fn stream(&self, req: http::Request<Bytes>) -> Result<http::Response<Body>> {
        let scripted = self.scripted.lock().unwrap().pop_front();
        if let Some(res) = scripted {
            self.seen.lock().unwrap().push(Seen {
                uri: req.uri().to_string(),
                headers: req.headers().clone(),
                body: req.body().clone(),
            });
            return Ok(res);
        }
        Ok(self.answer(&req).map(|b| {
            http_body_util::Full::new(b)
                .map_err(|never| match never {})
                .boxed_unsync()
        }))
    }
}

// ---------- Storage ----------

/// Changes a row in place, as another request would.
pub type RowHook = Box<dyn FnMut(&mut StoredConnection) + Send>;

/// Connection rows with the production semantics the core relies on.
#[derive(Default)]
pub struct MemRepo {
    pub rows: Mutex<BTreeMap<ConnectionId, StoredConnection>>,
    pub gets: AtomicUsize,
    /// Run on the given `get` (1-based), before reading: another request
    /// changing the row meanwhile.
    pub on_get: Mutex<Option<(usize, RowHook)>>,
    /// `list` shows nothing: a row stored by a racing connect after the
    /// pipeline looked.
    pub hide_from_list: std::sync::atomic::AtomicBool,
}

impl MemRepo {
    pub fn row(&self, id: &ConnectionId) -> StoredConnection {
        self.rows.lock().unwrap()[id].clone()
    }
    pub fn insert(&self, row: StoredConnection) {
        self.rows
            .lock()
            .unwrap()
            .insert(row.connection.id.clone(), row);
    }
}

#[async_trait]
impl ConnectionRepo for MemRepo {
    async fn get(&self, user: &MacroUserId, id: &ConnectionId) -> Result<StoredConnection> {
        let n = self.gets.fetch_add(1, Ordering::SeqCst) + 1;
        let mut rows = self.rows.lock().unwrap();
        let row = rows
            .get_mut(id)
            .filter(|r| &r.connection.user == user)
            .ok_or(Error::NotFound)?;
        if let Some((at, hook)) = self.on_get.lock().unwrap().as_mut()
            && *at == n
        {
            hook(row);
        }
        Ok(row.clone())
    }
    async fn list(&self, user: &MacroUserId) -> Result<Vec<Connection>> {
        if self.hide_from_list.load(Ordering::SeqCst) {
            return Ok(Vec::new());
        }
        Ok(self
            .rows
            .lock()
            .unwrap()
            .values()
            .filter(|r| &r.connection.user == user)
            .map(|r| r.connection.clone())
            .collect())
    }
    async fn upsert(&self, mut row: StoredConnection) -> Result<StoredConnection> {
        let mut rows = self.rows.lock().unwrap();
        let same = rows
            .values()
            .find(|r| {
                r.connection.user == row.connection.user
                    && r.connection.provider == row.connection.provider
                    && r.connection.account.id == row.connection.account.id
            })
            .map(|r| (r.connection.id.clone(), r.version));
        match same {
            Some((id, version)) => {
                row.connection.id = id;
                row.version = version + 1;
            }
            None => row.version = 1,
        }
        rows.insert(row.connection.id.clone(), row.clone());
        Ok(row)
    }
    async fn swap_sealed(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        version: u64,
        sealed: Sealed,
        expires_at: Option<u64>,
        issued_at: Option<u64>,
    ) -> Result<bool> {
        let mut rows = self.rows.lock().unwrap();
        let row = rows
            .get_mut(id)
            .filter(|r| &r.connection.user == user)
            .ok_or(Error::NotFound)?;
        if row.version != version {
            return Ok(false);
        }
        row.sealed = sealed;
        row.expires_at = expires_at;
        row.issued_at = issued_at;
        row.version += 1;
        Ok(true)
    }
    async fn set_status(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        status: Status,
    ) -> Result<()> {
        let mut rows = self.rows.lock().unwrap();
        let row = rows
            .get_mut(id)
            .filter(|r| &r.connection.user == user)
            .ok_or(Error::NotFound)?;
        row.connection.status = status;
        Ok(())
    }
    async fn delete(&self, user: &MacroUserId, id: &ConnectionId) -> Result<()> {
        let mut rows = self.rows.lock().unwrap();
        match rows.get(id) {
            Some(r) if &r.connection.user == user => {
                rows.remove(id);
                Ok(())
            }
            _ => Err(Error::NotFound),
        }
    }
    async fn expiring(
        &self,
        before: u64,
        limit: usize,
    ) -> Result<Vec<(MacroUserId, ConnectionId)>> {
        let rows = self.rows.lock().unwrap();
        let mut due: Vec<&StoredConnection> = rows
            .values()
            .filter(|r| {
                r.connection.status == Status::Active && r.expires_at.is_some_and(|t| t < before)
            })
            .collect();
        due.sort_by_key(|r| (r.expires_at, r.connection.id.clone()));
        Ok(due
            .into_iter()
            .take(limit)
            .map(|r| (r.connection.user.clone(), r.connection.id.clone()))
            .collect())
    }
}

#[derive(Default)]
pub struct MemSessions {
    pub sessions: Mutex<BTreeMap<SessionId, StoredSession>>,
    /// `finish` answers `Invalid`, as if another request finished first.
    pub refuse_finish: std::sync::atomic::AtomicBool,
}

impl MemSessions {
    pub fn get(&self, id: &SessionId) -> StoredSession {
        self.sessions.lock().unwrap()[id].clone()
    }
}

#[async_trait]
impl SessionRepo for MemSessions {
    async fn create(&self, session: StoredSession) -> Result<()> {
        self.sessions
            .lock()
            .unwrap()
            .insert(session.id.clone(), session);
        Ok(())
    }
    async fn pending(&self, id: &SessionId) -> Result<StoredSession> {
        self.sessions
            .lock()
            .unwrap()
            .get(id)
            .filter(|s| matches!(s.outcome, SessionOutcome::Pending))
            .cloned()
            .ok_or(Error::NotFound)
    }
    async fn set_state(&self, id: &SessionId, state: FlowState) -> Result<()> {
        let mut sessions = self.sessions.lock().unwrap();
        let s = sessions
            .get_mut(id)
            .filter(|s| matches!(s.outcome, SessionOutcome::Pending))
            .ok_or(Error::NotFound)?;
        s.state = state;
        Ok(())
    }
    async fn swap_state(
        &self,
        id: &SessionId,
        expected: &FlowState,
        new: FlowState,
    ) -> Result<bool> {
        let mut sessions = self.sessions.lock().unwrap();
        let s = sessions
            .get_mut(id)
            .filter(|s| matches!(s.outcome, SessionOutcome::Pending))
            .ok_or(Error::NotFound)?;
        if &s.state != expected {
            return Ok(false);
        }
        s.state = new;
        Ok(true)
    }
    async fn finish(&self, id: &SessionId, outcome: SessionOutcome) -> Result<()> {
        if self.refuse_finish.load(Ordering::SeqCst) {
            return Err(Error::Invalid("finished".into()));
        }
        let mut sessions = self.sessions.lock().unwrap();
        let s = sessions.get_mut(id).ok_or(Error::NotFound)?;
        if !matches!(s.outcome, SessionOutcome::Pending) {
            return Err(Error::Invalid("finished".into()));
        }
        s.outcome = outcome;
        Ok(())
    }
    async fn outcome(&self, user: &MacroUserId, id: &SessionId) -> Result<SessionOutcome> {
        self.sessions
            .lock()
            .unwrap()
            .get(id)
            .filter(|s| &s.user == user)
            .map(|s| s.outcome.clone())
            .ok_or(Error::NotFound)
    }
    async fn overdue(&self, now: u64, limit: usize) -> Result<Vec<SessionId>> {
        Ok(self
            .sessions
            .lock()
            .unwrap()
            .values()
            .filter(|s| matches!(s.outcome, SessionOutcome::Pending) && s.expires_at < now)
            .take(limit)
            .map(|s| s.id.clone())
            .collect())
    }
}

/// Sealed bytes are user, connection, kind (`key`, `token`, or `bare`: a token with no refresh
/// token), access and expiry, one per line; opening checks the
/// binding, and bytes that don't open are `NeedsReauth`, as a real vault answers. `broken` makes
/// every open fail `Unavailable` (a vault outage).
#[derive(Default)]
pub struct PlainVault {
    pub broken: std::sync::atomic::AtomicBool,
}

#[async_trait]
impl Vault for PlainVault {
    async fn seal(&self, user: &MacroUserId, id: &ConnectionId, c: &Credential) -> Result<Sealed> {
        let access = access_of(c).unwrap_or_default();
        let exp = c.expires_at().map(|t| t.to_string()).unwrap_or_default();
        let kind = match c {
            Credential::Key(_) => "key",
            Credential::Token { refresh: None, .. } => "bare",
            _ => "token",
        };
        Ok(Sealed(
            format!("{user}\n{}\n{kind}\n{access}\n{exp}", id.0).into_bytes(),
        ))
    }
    async fn open(&self, user: &MacroUserId, id: &ConnectionId, s: &Sealed) -> Result<Credential> {
        if self.broken.load(Ordering::SeqCst) {
            return Err(Error::Unavailable);
        }
        let unusable = || Error::NeedsReauth(id.clone());
        let text = String::from_utf8(s.0.clone()).map_err(|_| unusable())?;
        let parts: Vec<&str> = text.split('\n').collect();
        let [u, c, kind, access, exp] = parts[..] else {
            return Err(unusable());
        };
        if u != user.to_string() || c != id.0 {
            return Err(unusable());
        }
        Ok(match kind {
            "key" => Credential::Key(Secret(access.into())),
            "bare" => Credential::Token {
                access: Secret(access.into()),
                refresh: None,
                expires_at: exp.parse().ok(),
            },
            _ => token(access, exp.parse().ok()),
        })
    }
}

pub struct NoSecrets;
#[async_trait]
impl Secrets for NoSecrets {
    async fn provider(&self, _: &ProviderId) -> Result<ProviderSecrets> {
        Ok(ProviderSecrets::default())
    }
}

pub struct NoClients;
#[async_trait]
impl ClientRegistry for NoClients {
    async fn current(&self, _: &Url) -> Result<Option<OAuthClient>> {
        Ok(None)
    }
    async fn get(&self, _: &Url, _: &ClientId) -> Result<Option<OAuthClient>> {
        Ok(None)
    }
    async fn put_if_absent(&self, _: &Url, client: OAuthClient) -> Result<OAuthClient> {
        Ok(client)
    }
}

/// One tokio mutex per connection.
#[derive(Default)]
pub struct MemLock {
    locks: Mutex<BTreeMap<ConnectionId, Arc<tokio::sync::Mutex<()>>>>,
}

#[async_trait]
impl RefreshLock for MemLock {
    async fn acquire(&self, id: &ConnectionId) -> Result<Box<dyn Send>> {
        let lock = self
            .locks
            .lock()
            .unwrap()
            .entry(id.clone())
            .or_default()
            .clone();
        Ok(Box::new(lock.lock_owned().await))
    }
}

#[derive(Default)]
pub struct RecEvents(pub Mutex<Vec<Event>>);
#[async_trait]
impl Events for RecEvents {
    async fn publish(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
}

#[derive(Default)]
pub struct RecAudit(pub Mutex<Vec<AuditEntry>>);
#[async_trait]
impl Audit for RecAudit {
    async fn record(&self, entry: AuditEntry) {
        self.0.lock().unwrap().push(entry);
    }
}

pub struct At(pub AtomicU64);
impl Clock for At {
    fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Default)]
pub struct SeqIds(AtomicU64);
impl Ids for SeqIds {
    fn connection_id(&self) -> ConnectionId {
        ConnectionId(format!("conn_{}", self.0.fetch_add(1, Ordering::SeqCst)))
    }
    fn session_id(&self) -> SessionId {
        SessionId(format!("sess_{}", self.0.fetch_add(1, Ordering::SeqCst)))
    }
    fn token(&self, bytes: usize) -> String {
        format!(
            "{:0>width$}",
            self.0.fetch_add(1, Ordering::SeqCst),
            width = bytes
        )
    }
}

// ---------- The provider ----------

/// Paths under `BASE`; absolute URLs only on `ALLOWED_HOST`.
pub struct OneHost;
impl Endpoints for OneHost {
    fn resolve(&self, _: &ConnectionConfig, uri: &http::Uri) -> Result<Url> {
        if let Some(host) = uri.host() {
            if host != ALLOWED_HOST || uri.scheme_str() != Some("https") || uri.port().is_some() {
                return Err(Error::Invalid("not an allowed host".into()));
            }
            return Url::parse(&uri.to_string()).map_err(|_| Error::Invalid("bad URL".into()));
        }
        let path = uri.path_and_query().map(|p| p.as_str()).unwrap_or("/");
        Url::parse(&format!("{BASE}{path}")).map_err(|_| Error::Invalid("bad path".into()))
    }
}

pub struct Bearer;
impl Signer for Bearer {
    fn sign(
        &self,
        c: &Credential,
        _: &ConnectionConfig,
        req: &mut http::Request<Bytes>,
    ) -> Result<()> {
        let access = access_of(c).ok_or(Error::Unavailable)?;
        req.headers_mut().insert(
            http::header::AUTHORIZATION,
            format!("Bearer {access}")
                .parse()
                .map_err(|_| Error::Unavailable)?,
        );
        Ok(())
    }
}

/// 401 → expired, 403 → revoked, 429 → rate limited (Retry-After),
/// `WWW-Authenticate: insufficient_scope` → missing scope.
pub struct ByStatus;
impl Classify for ByStatus {
    fn classify(&self, head: &http::response::Parts, _: &[u8]) -> Verdict {
        if head
            .headers
            .get(http::header::WWW_AUTHENTICATE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains("insufficient_scope"))
        {
            return Verdict::MissingScope(vec![Scope("files:write".into())]);
        }
        match head.status.as_u16() {
            401 => Verdict::Expired,
            403 => Verdict::Revoked,
            429 => Verdict::RateLimited {
                retry_after_secs: head
                    .headers
                    .get(http::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok()?.parse().ok())
                    .unwrap_or(1),
            },
            _ => Verdict::Fine,
        }
    }
}

/// Slack-style: a JSON 200 with `"ok":false` means the token is bad. Asks
/// for up to 4 KiB of JSON; records the length of each body it was given.
#[derive(Default)]
pub struct SlackLike {
    pub saw: Arc<Mutex<Vec<usize>>>,
}
impl Classify for SlackLike {
    fn peek(&self, head: &http::response::Parts) -> usize {
        if head
            .headers
            .get(http::header::CONTENT_TYPE)
            .is_some_and(|v| v == "application/json")
        {
            4096
        } else {
            0
        }
    }
    fn classify(&self, _: &http::response::Parts, body: &[u8]) -> Verdict {
        self.saw.lock().unwrap().push(body.len());
        if body.starts_with(br#"{"ok":false"#) {
            Verdict::Expired
        } else {
            Verdict::Fine
        }
    }
}

/// What the refresher does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshPlan {
    /// A new token `<account>-<n+1>`, live at the vendor, expiring in `TTL`.
    Rotate,
    Revoked,
    /// The provider refused Macro's client (`invalid_client`) or was down.
    Unavailable,
    /// The provider hangs this many seconds, then fails as `Unavailable`.
    Stall(u64),
}

/// Counts refreshes, rotates `alice-1` to `alice-2`, records the config.
pub struct FakeRefresher {
    pub plan: Mutex<RefreshPlan>,
    /// Plans for one account (the token's part before its last `-`),
    /// overriding `plan`.
    pub by_account: Mutex<BTreeMap<String, RefreshPlan>>,
    pub calls: AtomicUsize,
    pub configs: Mutex<Vec<ConnectionConfig>>,
    pub http: Arc<FakeHttp>,
    pub clock: Arc<At>,
}

#[async_trait]
impl Refresher for FakeRefresher {
    async fn refresh(
        &self,
        c: &Credential,
        config: &ConnectionConfig,
        _: &dyn Transport,
    ) -> Result<Refreshed> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.configs.lock().unwrap().push(config.clone());
        // Let racing requests reach the lock while this one is inside.
        tokio::task::yield_now().await;
        let account = access_of(c)
            .and_then(|a| a.rsplit_once('-'))
            .map(|(a, _)| a);
        let plan = account
            .and_then(|a| self.by_account.lock().unwrap().get(a).copied())
            .unwrap_or(*self.plan.lock().unwrap());
        match plan {
            RefreshPlan::Rotate => {
                let old = access_of(c).ok_or(Error::Unavailable)?;
                let (account, n) = old.rsplit_once('-').ok_or(Error::Unavailable)?;
                let n: u64 = n.parse().map_err(|_| Error::Unavailable)?;
                let new = format!("{account}-{}", n + 1);
                self.http.live.lock().unwrap().remove(old);
                self.http.make_live(&new);
                Ok(Refreshed::Fresh(token(&new, Some(self.clock.now() + TTL))))
            }
            RefreshPlan::Revoked => Ok(Refreshed::Revoked),
            RefreshPlan::Unavailable => Err(Error::Unavailable),
            RefreshPlan::Stall(secs) => {
                tokio::time::sleep(std::time::Duration::from_secs(secs)).await;
                Err(Error::Unavailable)
            }
        }
    }
}

pub struct SharedRefresher(pub Arc<FakeRefresher>);
#[async_trait]
impl Refresher for SharedRefresher {
    async fn refresh(
        &self,
        c: &Credential,
        config: &ConnectionConfig,
        http: &dyn Transport,
    ) -> Result<Refreshed> {
        self.0.refresh(c, config, http).await
    }
}

/// Records each revocation's token and config; `fail` makes it fail.
#[derive(Default)]
pub struct FakeRevoker {
    pub revoked: Mutex<Vec<(String, ConnectionConfig)>>,
    pub fail: std::sync::atomic::AtomicBool,
}
pub struct SharedRevoker(pub Arc<FakeRevoker>);
#[async_trait]
impl Revoker for SharedRevoker {
    async fn revoke(
        &self,
        c: &Credential,
        config: &ConnectionConfig,
        _: &dyn Transport,
    ) -> Result<Revocation> {
        if self.0.fail.load(Ordering::SeqCst) {
            return Err(Error::Unavailable);
        }
        self.0
            .revoked
            .lock()
            .unwrap()
            .push((access_of(c).unwrap_or_default().to_owned(), config.clone()));
        Ok(Revocation::Revoked)
    }
}

/// `GET /me`: the account is the token's part before the dash.
pub struct ByToken;
#[async_trait]
impl Identify for ByToken {
    async fn identify(&self, upstream: &dyn Upstream, _: &ConnectionConfig) -> Result<Identity> {
        let req = http::Request::get("/me").body(Bytes::new()).unwrap();
        let res = upstream.send(req).await?;
        if !res.status().is_success() {
            return Err(Error::Invalid("refused".into()));
        }
        let body = String::from_utf8(res.body().to_vec()).map_err(|_| Error::Unavailable)?;
        let account = body.split('-').next().unwrap_or_default().to_owned();
        Ok(Identity {
            account: Account {
                id: AccountId(account.clone()),
                label: account,
            },
            config: ConnectionConfig([("seen_by_identify".to_owned(), "yes".to_owned())].into()),
        })
    }
}

/// How the fake provider connects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// Redirect with `state`; the callback's `code` is `<account>-<n>`, the
    /// token it buys (made live); `error` declines.
    Oauth,
    /// One form with a secret `key` field; the key is the credential.
    KeyForm,
}

/// What the connect method was given, for assertions.
#[derive(Default)]
pub struct ConnectSeen {
    pub callbacks: Mutex<Vec<Url>>,
    pub scopes: Mutex<Vec<Vec<Scope>>>,
    pub exchanges: AtomicUsize,
}

pub struct FakeConnect {
    pub method: Method,
    pub http: Arc<FakeHttp>,
    pub clock: Arc<At>,
    pub seen: Arc<ConnectSeen>,
}

const REDIRECTED: &[u8] = b"redirected:";
const ASKED: &[u8] = b"asked";

#[async_trait]
impl ConnectMethod for FakeConnect {
    async fn advance(
        &self,
        ctx: &ConnectContext<'_>,
        state: FlowState,
        input: Input,
    ) -> Result<Advance> {
        self.seen
            .callbacks
            .lock()
            .unwrap()
            .push(ctx.callback.clone());
        self.seen.scopes.lock().unwrap().push(ctx.scopes.to_vec());
        match (self.method, input) {
            (Method::Oauth, Input::Start) => {
                let oauth = oauth_state(ctx.session, ctx.ids);
                let mut url = Url::parse("https://auth.example.com/authorize").unwrap();
                url.query_pairs_mut()
                    .append_pair("redirect_uri", ctx.callback.as_str())
                    .append_pair("state", &oauth);
                let kept = [REDIRECTED, oauth.as_bytes()].concat();
                Ok(Advance::Show(Step::Redirect(url), FlowState(kept)))
            }
            (Method::Oauth, Input::Callback(q)) => {
                let kept = state.0.strip_prefix(REDIRECTED).unwrap_or_default();
                if q.get("state").map(String::as_bytes) != Some(kept) {
                    return Err(Error::Invalid("state does not match".into()));
                }
                if q.contains_key("error") {
                    return Err(Error::Invalid("declined".into()));
                }
                let code = q.get("code").ok_or(Error::Invalid("no code".into()))?;
                self.seen.exchanges.fetch_add(1, Ordering::SeqCst);
                self.http.make_live(code);
                Ok(Advance::Done(Grant {
                    credential: token(code, Some(self.clock.now() + TTL)),
                    config: ConnectionConfig::default(),
                    scopes: vec![Scope("read".into())],
                    client: Some(ClientId("acme-client".into())),
                }))
            }
            (Method::KeyForm, Input::Start) => Ok(Advance::Show(
                Step::Form(vec![
                    Field {
                        name: "workspace".into(),
                        label: "Workspace".into(),
                        secret: false,
                        config: true,
                        note: None,
                    },
                    Field {
                        name: "key".into(),
                        label: "API key".into(),
                        secret: true,
                        config: false,
                        note: None,
                    },
                ]),
                FlowState(ASKED.to_vec()),
            )),
            (Method::KeyForm, Input::Form(form)) if state.0 == ASKED => {
                let key = form.get("key").ok_or(Error::Invalid("no key".into()))?;
                Ok(Advance::Done(Grant {
                    credential: Credential::Key(key.clone()),
                    config: ConnectionConfig::default(),
                    scopes: vec![],
                    client: None,
                }))
            }
            _ => Err(Error::Invalid("unexpected step".into())),
        }
    }
}

pub struct OneProvider(pub Arc<ProviderSpec>);
#[async_trait]
impl Catalog for OneProvider {
    async fn list(&self) -> Result<Vec<Provider>> {
        Ok(vec![self.0.info.clone()])
    }
    async fn get(&self, id: &ProviderId, _: &ConnectionConfig) -> Result<Arc<ProviderSpec>> {
        if id.0 == PROVIDER {
            Ok(self.0.clone())
        } else {
            Err(Error::NotFound)
        }
    }
    async fn for_target(
        &self,
        target: &crate::model::ConnectTarget,
    ) -> Result<(ProviderId, Arc<ProviderSpec>)> {
        match target {
            crate::model::ConnectTarget::Provider(id) if id.0 == PROVIDER => {
                Ok((id.clone(), self.0.clone()))
            }
            _ => Err(Error::NotFound),
        }
    }
}

// ---------- The harness ----------

/// How to build a harness.
pub struct Setup {
    pub method: Method,
    pub classify: Box<dyn Classify>,
    pub refresher: bool,
    pub revoker: bool,
    pub alias_for_acme: bool,
    pub hosted_origin: Option<Url>,
}

impl Default for Setup {
    fn default() -> Self {
        Setup {
            method: Method::Oauth,
            classify: Box::new(ByStatus),
            refresher: true,
            revoker: true,
            alias_for_acme: false,
            hosted_origin: None,
        }
    }
}

/// A service on the fakes, every fake kept for inspection.
pub struct Harness {
    pub service: ConnectorService,
    pub http: Arc<FakeHttp>,
    pub repo: Arc<MemRepo>,
    pub sessions: Arc<MemSessions>,
    pub vault: Arc<PlainVault>,
    pub events: Arc<RecEvents>,
    pub audit: Arc<RecAudit>,
    pub clock: Arc<At>,
    pub refresher: Arc<FakeRefresher>,
    pub revoker: Arc<FakeRevoker>,
    pub connect: Arc<ConnectSeen>,
}

impl Harness {
    pub fn new() -> Harness {
        Harness::with(Setup::default())
    }

    pub fn with(setup: Setup) -> Harness {
        let http = Arc::new(FakeHttp::default());
        let clock = Arc::new(At(AtomicU64::new(T0)));
        let refresher = Arc::new(FakeRefresher {
            plan: Mutex::new(RefreshPlan::Rotate),
            by_account: Mutex::default(),
            calls: AtomicUsize::new(0),
            configs: Mutex::new(Vec::new()),
            http: http.clone(),
            clock: clock.clone(),
        });
        let revoker = Arc::new(FakeRevoker::default());
        let connect = Arc::new(ConnectSeen::default());
        let spec = Arc::new(ProviderSpec {
            info: Provider {
                id: provider(),
                name: "Acme".into(),
                kind: ProviderKind::Api,
                icon_url: None,
                scopes: vec![ScopeInfo {
                    scope: Scope("read".into()),
                    description: "Read".into(),
                }],
            },
            connect: Box::new(FakeConnect {
                method: setup.method,
                http: http.clone(),
                clock: clock.clone(),
                seen: connect.clone(),
            }),
            identify: Box::new(ByToken),
            endpoints: Box::new(OneHost),
            signer: Box::new(Bearer),
            classify: setup.classify,
            refresher: setup
                .refresher
                .then(|| Box::new(SharedRefresher(refresher.clone())) as Box<dyn Refresher>),
            revoker: setup
                .revoker
                .then(|| Box::new(SharedRevoker(revoker.clone())) as Box<dyn Revoker>),
        });
        let repo = Arc::new(MemRepo::default());
        let sessions = Arc::new(MemSessions::default());
        let vault = Arc::new(PlainVault::default());
        let events = Arc::new(RecEvents::default());
        let audit = Arc::new(RecAudit::default());
        let ids = Arc::new(SeqIds::default());
        let ports = Ports {
            http: http.clone(),
            connections: repo.clone(),
            sessions: sessions.clone(),
            vault: vault.clone(),
            secrets: Arc::new(NoSecrets),
            clients: Arc::new(NoClients),
            refresh_lock: Arc::new(MemLock::default()),
            events: events.clone(),
            audit: audit.clone(),
            clock: clock.clone(),
            ids: ids.clone(),
        };
        let mut config =
            ServiceConfig::new(Url::parse(ORIGIN).unwrap(), vec![Url::parse(WEB).unwrap()]);
        config.alias_origins = vec![AliasOrigin {
            origin: Url::parse(ALIAS).unwrap(),
            callback_for: if setup.alias_for_acme {
                vec![provider()]
            } else {
                vec![]
            },
        }];
        config.hosted_origin = setup.hosted_origin;
        Harness {
            service: ConnectorService::new(ports, Arc::new(OneProvider(spec)), config),
            http,
            repo,
            sessions,
            vault,
            events,
            audit,
            clock,
            refresher,
            revoker,
            connect,
        }
    }

    pub fn set_now(&self, t: u64) {
        self.clock.0.store(t, Ordering::SeqCst);
    }

    /// Stores a connection for `user` holding token `access` (made live),
    /// issued by client `acme-client`.
    pub async fn stored(
        &self,
        user: &MacroUserId,
        id: &str,
        access: &str,
        expires_at: Option<u64>,
    ) -> ConnectionId {
        self.stored_credential(user, id, access, token(access, expires_at))
            .await
    }

    /// `stored`, for a token with no refresh token.
    pub async fn stored_without_refresh(
        &self,
        user: &MacroUserId,
        id: &str,
        access: &str,
        expires_at: Option<u64>,
    ) -> ConnectionId {
        let credential = Credential::Token {
            access: Secret(access.into()),
            refresh: None,
            expires_at,
        };
        self.stored_credential(user, id, access, credential).await
    }

    async fn stored_credential(
        &self,
        user: &MacroUserId,
        id: &str,
        access: &str,
        credential: Credential,
    ) -> ConnectionId {
        let id = ConnectionId(id.into());
        self.http.make_live(access);
        let expires_at = credential.expires_at();
        let sealed = self.vault.seal(user, &id, &credential).await.unwrap();
        self.repo.insert(StoredConnection {
            connection: Connection {
                id: id.clone(),
                user: user.clone(),
                provider: provider(),
                account: Account {
                    id: AccountId(access.split('-').next().unwrap_or_default().into()),
                    label: access.into(),
                },
                scopes: vec![],
                status: Status::Active,
            },
            config: ConnectionConfig::default(),
            sealed,
            client: Some(ClientId("acme-client".into())),
            expires_at,
            issued_at: None,
            version: 1,
        });
        id
    }

    /// The token a stored row holds.
    pub async fn token_of(&self, id: &ConnectionId) -> String {
        let row = self.repo.row(id);
        let c = self
            .vault
            .open(&row.connection.user, id, &row.sealed)
            .await
            .unwrap();
        access_of(&c).unwrap_or_default().to_owned()
    }

    pub fn events(&self) -> Vec<Event> {
        self.events.0.lock().unwrap().clone()
    }

    pub fn refreshes(&self) -> usize {
        self.refresher.calls.load(Ordering::SeqCst)
    }
}

/// The config key the issuing client reaches refreshers under.
pub fn issuing_client(config: &ConnectionConfig) -> Option<&str> {
    config.0.get(ISSUING_CLIENT_KEY).map(String::as_str)
}

/// A request with an empty body.
pub fn get(uri: &str) -> http::Request<Bytes> {
    http::Request::get(uri).body(Bytes::new()).unwrap()
}

/// A response whose body is fed chunk by chunk through the returned sender,
/// with no length.
pub fn streamed(
    content_type: &str,
) -> (
    tokio::sync::mpsc::UnboundedSender<std::result::Result<Bytes, crate::model::BoxError>>,
    http::Response<Body>,
) {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let stream = futures::stream::unfold(rx, |mut rx| async move {
        rx.recv()
            .await
            .map(|c: std::result::Result<Bytes, crate::model::BoxError>| {
                (c.map(http_body::Frame::data), rx)
            })
    });
    let body = http_body_util::StreamBody::new(stream).boxed_unsync();
    let res = http::Response::builder()
        .header(http::header::CONTENT_TYPE, content_type)
        .body(body)
        .unwrap();
    (tx, res)
}

/// A whole response with a `Content-Length`.
pub fn whole(status: u16, content_type: &str, body: &'static str) -> http::Response<Body> {
    http::Response::builder()
        .status(status)
        .header(http::header::CONTENT_TYPE, content_type)
        .header(http::header::CONTENT_LENGTH, body.len())
        .body(
            http_body_util::Full::new(Bytes::from_static(body.as_bytes()))
                .map_err(|never| match never {})
                .boxed_unsync(),
        )
        .unwrap()
}

/// Reads a body to its end.
pub async fn read(body: Body) -> Bytes {
    body.collect().await.unwrap().to_bytes()
}

/// Every span name and field value, and every event field, as text, for
/// the thread that turned capturing on. Installed as the global default:
/// a scoped default races other tests' threads for callsite interest.
struct Capture;

thread_local! {
    static CAPTURED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

static SPAN_IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Captures this thread's spans and logs until the returned text is read.
pub fn capture() {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| {
        tracing::subscriber::set_global_default(Capture).unwrap();
    });
    CAPTURED.with(|c| *c.borrow_mut() = Some(String::new()));
}

pub fn captured() -> String {
    CAPTURED.with(|c| c.borrow_mut().take()).unwrap_or_default()
}

fn append(f: impl FnOnce(&mut String)) {
    CAPTURED.with(|c| {
        if let Some(text) = c.borrow_mut().as_mut() {
            f(text)
        }
    });
}

struct Fields<'a>(&'a mut String);

impl tracing::field::Visit for Fields<'_> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0.push_str(&format!(" {}={value:?}", field.name()));
    }
}

impl tracing::Subscriber for Capture {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        append(|text| {
            text.push_str(&format!("\nspan {}", span.metadata().name()));
            span.record(&mut Fields(text));
        });
        tracing::span::Id::from_u64(SPAN_IDS.fetch_add(1, Ordering::SeqCst))
    }
    fn record(&self, _: &tracing::span::Id, values: &tracing::span::Record<'_>) {
        append(|text| values.record(&mut Fields(text)));
    }
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        append(|text| {
            text.push_str(&format!("\nevent {}", event.metadata().name()));
            event.record(&mut Fields(text));
        });
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}
