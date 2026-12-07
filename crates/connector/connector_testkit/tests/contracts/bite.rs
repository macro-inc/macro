//! The suites bite: each fails on an adapter that breaks one promise it
//! checks, with the panic naming the case that caught it.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use connector_core::model::{
    AuditEntry, Connection, ConnectionId, Credential, Error, Event, FlowState, Result, Sealed,
    SessionId, SessionOutcome, Status, StoredConnection, StoredSession,
};
use connector_core::ports::outbound::{
    Audit, ClientRegistry, Clock, ConnectionRepo, Events, Ids, MacroTokens, RefreshLock, Secrets,
    SessionRepo, Vault,
};
use url::Url;

use super::*;

// ---------- ConnectionRepo ----------

/// `MemConnectionRepo` with one flaw.
struct BrokenRepo {
    inner: MemConnectionRepo,
    flaw: RepoFlaw,
}

enum RepoFlaw {
    /// `get` returns any user's row.
    IgnoresOwner,
    /// `swap_sealed` swaps at any version.
    NoVersionCheck,
    /// A reconnect replaces the row with one under the new ID.
    ReconnectMakesNewRow,
    /// `expiring` includes rows that need reauthorization.
    ExpiringIgnoresStatus,
}

impl BrokenRepo {
    fn new(flaw: RepoFlaw) -> Self {
        BrokenRepo {
            inner: MemConnectionRepo::new(),
            flaw,
        }
    }
}

#[async_trait]
impl ConnectionRepo for BrokenRepo {
    async fn get(&self, user: &MacroUserId, id: &ConnectionId) -> Result<StoredConnection> {
        match self.flaw {
            RepoFlaw::IgnoresOwner => self
                .inner
                .rows()
                .into_iter()
                .find(|r| &r.connection.id == id)
                .ok_or(Error::NotFound),
            _ => self.inner.get(user, id).await,
        }
    }

    async fn list(&self, user: &MacroUserId) -> Result<Vec<Connection>> {
        self.inner.list(user).await
    }

    async fn upsert(&self, row: StoredConnection) -> Result<StoredConnection> {
        if let RepoFlaw::ReconnectMakesNewRow = self.flaw {
            let same = self
                .inner
                .list(&row.connection.user)
                .await?
                .into_iter()
                .find(|c| {
                    c.provider == row.connection.provider
                        && c.account.id == row.connection.account.id
                });
            if let Some(old) = same {
                self.inner.delete(&old.user, &old.id).await?;
            }
        }
        self.inner.upsert(row).await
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
        let version = match self.flaw {
            RepoFlaw::NoVersionCheck => self.inner.get(user, id).await?.version,
            _ => version,
        };
        self.inner
            .swap_sealed(user, id, version, sealed, expires_at, issued_at)
            .await
    }

    async fn set_status(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        status: Status,
    ) -> Result<()> {
        self.inner.set_status(user, id, status).await
    }

    async fn delete(&self, user: &MacroUserId, id: &ConnectionId) -> Result<()> {
        self.inner.delete(user, id).await
    }

    async fn expiring(
        &self,
        before: u64,
        limit: usize,
    ) -> Result<Vec<(MacroUserId, ConnectionId)>> {
        match self.flaw {
            RepoFlaw::ExpiringIgnoresStatus => {
                let mut due: Vec<StoredConnection> = self
                    .inner
                    .rows()
                    .into_iter()
                    .filter(|r| r.expires_at.is_some_and(|at| at < before))
                    .collect();
                due.sort_by_key(|r| (r.expires_at, r.connection.id.clone()));
                Ok(due
                    .into_iter()
                    .take(limit)
                    .map(|r| (r.connection.user, r.connection.id))
                    .collect())
            }
            _ => self.inner.expiring(before, limit).await,
        }
    }
}

#[tokio::test]
#[should_panic(expected = "connection_repo/ownership")]
async fn connection_repo_catches_a_repo_ignoring_the_owner() {
    contracts::connection_repo(&BrokenRepo::new(RepoFlaw::IgnoresOwner)).await;
}

#[tokio::test]
#[should_panic(expected = "connection_repo/swap_sealed")]
async fn connection_repo_catches_a_swap_without_version_check() {
    contracts::connection_repo(&BrokenRepo::new(RepoFlaw::NoVersionCheck)).await;
}

#[tokio::test]
#[should_panic(expected = "connection_repo/reconnect_keeps_id")]
async fn connection_repo_catches_a_reconnect_that_changes_the_id() {
    contracts::connection_repo(&BrokenRepo::new(RepoFlaw::ReconnectMakesNewRow)).await;
}

#[tokio::test]
#[should_panic(expected = "connection_repo/expiring")]
async fn connection_repo_catches_expiring_rows_that_need_reauth() {
    contracts::connection_repo(&BrokenRepo::new(RepoFlaw::ExpiringIgnoresStatus)).await;
}

// ---------- SessionRepo ----------

struct BrokenSessions {
    inner: MemSessionRepo,
    flaw: SessionFlaw,
    /// Outcomes a later `finish` wrote over earlier ones (`LastFinishWins`).
    overwritten: Mutex<HashMap<SessionId, SessionOutcome>>,
}

enum SessionFlaw {
    /// Every `finish` succeeds and the last one wins.
    LastFinishWins,
    /// `swap_state` reads, then writes without checking: every swap wins.
    SwapAlwaysWins,
    /// `outcome` answers for any user's session.
    OutcomeIgnoresOwner,
    /// `overdue` includes sessions at their expiry second.
    OverdueAtExpiry,
}

impl BrokenSessions {
    fn new(flaw: SessionFlaw) -> Self {
        BrokenSessions {
            inner: MemSessionRepo::new(),
            flaw,
            overwritten: Mutex::new(HashMap::new()),
        }
    }
}

#[async_trait]
impl SessionRepo for BrokenSessions {
    async fn create(&self, session: StoredSession) -> Result<()> {
        self.inner.create(session).await
    }

    async fn pending(&self, id: &SessionId) -> Result<StoredSession> {
        self.inner.pending(id).await
    }

    async fn set_state(&self, id: &SessionId, state: FlowState) -> Result<()> {
        self.inner.set_state(id, state).await
    }

    async fn swap_state(
        &self,
        id: &SessionId,
        expected: &FlowState,
        new: FlowState,
    ) -> Result<bool> {
        match self.flaw {
            SessionFlaw::SwapAlwaysWins => self.inner.set_state(id, new).await.map(|()| true),
            _ => self.inner.swap_state(id, expected, new).await,
        }
    }

    async fn finish(&self, id: &SessionId, outcome: SessionOutcome) -> Result<()> {
        match self.flaw {
            SessionFlaw::LastFinishWins => match self.inner.finish(id, outcome.clone()).await {
                Ok(()) | Err(Error::Invalid(_)) => {
                    self.overwritten
                        .lock()
                        .expect("unpoisoned")
                        .insert(id.clone(), outcome);
                    Ok(())
                }
                Err(e) => Err(e),
            },
            _ => self.inner.finish(id, outcome).await,
        }
    }

    async fn outcome(&self, user: &MacroUserId, id: &SessionId) -> Result<SessionOutcome> {
        match self.flaw {
            SessionFlaw::OutcomeIgnoresOwner => self
                .inner
                .sessions()
                .into_iter()
                .find(|s| &s.id == id)
                .map(|s| s.outcome)
                .ok_or(Error::NotFound),
            _ => {
                let stored = self.inner.outcome(user, id).await?;
                let overwritten = self
                    .overwritten
                    .lock()
                    .expect("unpoisoned")
                    .get(id)
                    .cloned();
                Ok(overwritten.unwrap_or(stored))
            }
        }
    }

    async fn overdue(&self, now: u64, limit: usize) -> Result<Vec<SessionId>> {
        match self.flaw {
            SessionFlaw::OverdueAtExpiry => Ok(self
                .inner
                .sessions()
                .into_iter()
                .filter(|s| matches!(s.outcome, SessionOutcome::Pending) && s.expires_at <= now)
                .take(limit)
                .map(|s| s.id)
                .collect()),
            _ => self.inner.overdue(now, limit).await,
        }
    }
}

#[tokio::test]
#[should_panic(expected = "session_repo/finish_once")]
async fn session_repo_catches_a_second_finish_winning() {
    contracts::session_repo(&BrokenSessions::new(SessionFlaw::LastFinishWins)).await;
}

#[tokio::test]
#[should_panic(expected = "session_repo/swap_state")]
async fn session_repo_bites_a_swap_that_always_wins() {
    contracts::session_repo(&BrokenSessions::new(SessionFlaw::SwapAlwaysWins)).await;
}

#[tokio::test]
#[should_panic(expected = "session_repo/owner_only")]
async fn session_repo_catches_outcomes_for_anyone() {
    contracts::session_repo(&BrokenSessions::new(SessionFlaw::OutcomeIgnoresOwner)).await;
}

#[tokio::test]
#[should_panic(expected = "session_repo/overdue")]
async fn session_repo_catches_overdue_at_the_expiry_second() {
    contracts::session_repo(&BrokenSessions::new(SessionFlaw::OverdueAtExpiry)).await;
}

// ---------- Vault ----------

struct BrokenVault {
    inner: FakeVault,
    flaw: VaultFlaw,
    /// Seals handed out so far, to hand out again (`Deterministic`).
    seals: Mutex<HashMap<String, Sealed>>,
}

enum VaultFlaw {
    /// No binding: every value is sealed for one fixed (user, connection).
    Unbound,
    /// Binds user and connection without a separator.
    NoSeparator,
    /// Appends the secrets to the sealed bytes.
    Leaky,
    /// The same credential always seals to the same bytes.
    Deterministic,
}

impl BrokenVault {
    fn new(flaw: VaultFlaw) -> Self {
        BrokenVault {
            inner: FakeVault::new(7),
            flaw,
            seals: Mutex::new(HashMap::new()),
        }
    }

    /// The (user, connection) the inner vault binds to.
    fn binding(&self, user: &MacroUserId, id: &ConnectionId) -> (MacroUserId, ConnectionId) {
        match self.flaw {
            VaultFlaw::Unbound => (
                super::user("anyone@example.com"),
                ConnectionId("anything".into()),
            ),
            VaultFlaw::NoSeparator => (
                super::user("anyone@example.com"),
                ConnectionId(format!("{user}{}", id.0)),
            ),
            VaultFlaw::Leaky | VaultFlaw::Deterministic => (user.clone(), id.clone()),
        }
    }
}

/// Every secret in `c`, joined.
fn secrets_in(c: &Credential) -> String {
    match c {
        Credential::Token {
            access, refresh, ..
        } => format!("{}{}", access.0, refresh.as_ref().map_or("", |r| &r.0)),
        Credential::Key(k) => k.0.clone(),
        Credential::Basic { password, .. } => password.0.clone(),
        Credential::SigningSecret { secret, .. } => secret.0.clone(),
        Credential::ClientCredentials {
            client_secret,
            token,
            ..
        } => format!(
            "{}{}",
            client_secret.0,
            token.as_ref().map_or("", |(t, _)| &t.0)
        ),
    }
}

#[async_trait]
impl Vault for BrokenVault {
    async fn seal(&self, user: &MacroUserId, id: &ConnectionId, c: &Credential) -> Result<Sealed> {
        let (bound_user, bound_id) = self.binding(user, id);
        let key = format!("{user}\0{}\0{}\0{c:?}", id.0, secrets_in(c));
        if let VaultFlaw::Deterministic = self.flaw
            && let Some(again) = self.seals.lock().expect("unpoisoned").get(&key)
        {
            return Ok(again.clone());
        }
        let mut sealed = self.inner.seal(&bound_user, &bound_id, c).await?;
        match self.flaw {
            VaultFlaw::Leaky => {
                let leaked = secrets_in(c).into_bytes();
                let len = u32::try_from(leaked.len()).expect("small").to_be_bytes();
                sealed.0.extend_from_slice(&leaked);
                sealed.0.extend_from_slice(&len);
            }
            VaultFlaw::Deterministic => {
                self.seals
                    .lock()
                    .expect("unpoisoned")
                    .insert(key, sealed.clone());
            }
            VaultFlaw::Unbound | VaultFlaw::NoSeparator => {}
        }
        Ok(sealed)
    }

    async fn open(&self, user: &MacroUserId, id: &ConnectionId, s: &Sealed) -> Result<Credential> {
        let (bound_user, bound_id) = self.binding(user, id);
        let mut bytes = s.0.clone();
        if let VaultFlaw::Leaky = self.flaw {
            let at = bytes
                .len()
                .checked_sub(4)
                .ok_or(Error::NeedsReauth(id.clone()))?;
            let len = u32::from_be_bytes(bytes[at..].try_into().expect("4 bytes"));
            let start = at
                .checked_sub(usize::try_from(len).expect("small"))
                .ok_or(Error::NeedsReauth(id.clone()))?;
            bytes.truncate(start);
        }
        self.inner
            .open(&bound_user, &bound_id, &Sealed(bytes))
            .await
            .map_err(|_| Error::NeedsReauth(id.clone()))
    }
}

#[tokio::test]
#[should_panic(expected = "vault/bound_to_user")]
async fn vault_catches_a_vault_without_associated_data() {
    contracts::vault(&BrokenVault::new(VaultFlaw::Unbound)).await;
}

#[tokio::test]
#[should_panic(expected = "vault/unambiguous_binding")]
async fn vault_catches_a_binding_without_a_separator() {
    contracts::vault(&BrokenVault::new(VaultFlaw::NoSeparator)).await;
}

#[tokio::test]
#[should_panic(expected = "vault/no_clear_secret")]
async fn vault_catches_secrets_in_the_sealed_bytes() {
    contracts::vault(&BrokenVault::new(VaultFlaw::Leaky)).await;
}

#[tokio::test]
#[should_panic(expected = "vault/fresh_nonce")]
async fn vault_catches_a_reused_nonce() {
    contracts::vault(&BrokenVault::new(VaultFlaw::Deterministic)).await;
}

// ---------- RefreshLock ----------

/// Lets everyone in at once.
struct NoLock;

#[async_trait]
impl RefreshLock for NoLock {
    async fn acquire(&self, _id: &ConnectionId) -> Result<Box<dyn Send>> {
        Ok(Box::new(()))
    }
}

/// One lock for every connection.
#[derive(Default)]
struct GlobalLock(Arc<tokio::sync::Mutex<()>>);

#[async_trait]
impl RefreshLock for GlobalLock {
    async fn acquire(&self, _id: &ConnectionId) -> Result<Box<dyn Send>> {
        Ok(Box::new(self.0.clone().lock_owned().await))
    }
}

/// Excludes, but dropping the guard never releases.
#[derive(Default)]
struct NeverReleases(MemRefreshLock);

#[async_trait]
impl RefreshLock for NeverReleases {
    async fn acquire(&self, id: &ConnectionId) -> Result<Box<dyn Send>> {
        let guard = self.0.acquire(id).await?;
        std::mem::forget(guard);
        Ok(Box::new(()))
    }
}

#[tokio::test(start_paused = true)]
#[should_panic(expected = "refresh_lock/exclusive")]
async fn refresh_lock_catches_a_lock_that_does_not_exclude() {
    contracts::refresh_lock(Arc::new(NoLock)).await;
}

#[tokio::test(start_paused = true)]
#[should_panic(expected = "refresh_lock/counted")]
async fn refresh_lock_counted_alone_catches_a_lock_that_does_not_exclude() {
    // `exclusive` runs first and catches this too; prove `counted` would.
    struct SkipFirstCase(NoLock);
    #[async_trait]
    impl RefreshLock for SkipFirstCase {
        async fn acquire(&self, id: &ConnectionId) -> Result<Box<dyn Send>> {
            if id.0 == "conn_lock_exclusive" {
                // Look exclusive to the first case only.
                static HELD: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
                return Ok(Box::new(HELD.lock().await));
            }
            self.0.acquire(id).await
        }
    }
    contracts::refresh_lock(Arc::new(SkipFirstCase(NoLock))).await;
}

#[tokio::test(start_paused = true)]
#[should_panic(expected = "refresh_lock/independent")]
async fn refresh_lock_catches_one_lock_for_every_connection() {
    contracts::refresh_lock(Arc::new(GlobalLock::default())).await;
}

#[tokio::test(start_paused = true)]
#[should_panic(expected = "refresh_lock/exclusive")]
async fn refresh_lock_catches_a_guard_that_never_releases() {
    contracts::refresh_lock(Arc::new(NeverReleases::default())).await;
}

// ---------- ClientRegistry ----------

struct BrokenRegistry {
    inner: MemClientRegistry,
    flaw: RegistryFlaw,
}

enum RegistryFlaw {
    /// `put_if_absent` always replaces.
    LastPutWins,
    /// `get` finds only the current client.
    ForgetsReplaced,
}

#[async_trait]
impl ClientRegistry for BrokenRegistry {
    async fn current(&self, issuer: &Url) -> Result<Option<OAuthClient>> {
        self.inner.current(issuer).await
    }

    async fn get(&self, issuer: &Url, id: &ClientId) -> Result<Option<OAuthClient>> {
        match self.flaw {
            RegistryFlaw::ForgetsReplaced => {
                Ok(self.inner.current(issuer).await?.filter(|c| &c.id == id))
            }
            RegistryFlaw::LastPutWins => self.inner.get(issuer, id).await,
        }
    }

    async fn put_if_absent(&self, issuer: &Url, client: OAuthClient) -> Result<OAuthClient> {
        match self.flaw {
            RegistryFlaw::LastPutWins => {
                self.inner.replace(issuer, client.clone());
                Ok(client)
            }
            RegistryFlaw::ForgetsReplaced => self.inner.put_if_absent(issuer, client).await,
        }
    }
}

#[tokio::test]
#[should_panic(expected = "client_registry/first_wins")]
async fn client_registry_catches_a_later_put_winning() {
    let registry = BrokenRegistry {
        inner: MemClientRegistry::new(),
        flaw: RegistryFlaw::LastPutWins,
    };
    contracts::client_registry(&registry).await;
}

#[tokio::test]
#[should_panic(expected = "client_registry/replaced")]
async fn client_registry_catches_forgotten_replaced_clients() {
    let registry = BrokenRegistry {
        inner: MemClientRegistry::new(),
        flaw: RegistryFlaw::ForgetsReplaced,
    };
    contracts::client_registry_with_replace(&registry, async |issuer, client| {
        registry.inner.replace(&issuer, client)
    })
    .await;
}

// ---------- Secrets ----------

/// Answers an unknown provider with empty secrets.
struct UnknownIsEmpty(MemSecrets);

#[async_trait]
impl Secrets for UnknownIsEmpty {
    async fn provider(&self, id: &ProviderId) -> Result<ProviderSecrets> {
        Ok(self.0.provider(id).await.unwrap_or_default())
    }
}

#[tokio::test]
#[should_panic(expected = "secrets/unknown")]
async fn secrets_catches_an_unknown_provider_answered() {
    let acme = ProviderId("acme".into());
    let secrets = UnknownIsEmpty(secrets_with(&acme, &Canaries::new(3)));
    contracts::secrets(&secrets, &acme, &ProviderId("nobody".into())).await;
}

// ---------- MacroTokens ----------

/// Accepts anything containing the valid token.
struct Lenient {
    valid: String,
    user: MacroUserId,
    refusal: Error,
}

impl MacroTokens for Lenient {
    fn verify(&self, bearer: &str) -> Result<MacroUserId> {
        if !bearer.is_empty() && bearer.contains(&self.valid) {
            Ok(self.user.clone())
        } else {
            Err(self.refusal.clone())
        }
    }
}

#[test]
#[should_panic(expected = "macro_tokens/refused")]
fn macro_tokens_catches_a_doubled_token_accepted() {
    let alice = user("tokens-alice@example.com");
    let tokens = Lenient {
        valid: "tut_valid-token".into(),
        user: alice.clone(),
        refusal: Error::Invalid("no".into()),
    };
    contracts::macro_tokens(&tokens, "tut_valid-token", &alice);
}

#[test]
#[should_panic(expected = "macro_tokens/refused")]
fn macro_tokens_catches_the_wrong_refusal() {
    struct NotFoundTokens(TestMacroTokens);
    impl MacroTokens for NotFoundTokens {
        fn verify(&self, bearer: &str) -> Result<MacroUserId> {
            self.0.verify(bearer).map_err(|_| Error::NotFound)
        }
    }
    let inner = TestMacroTokens::new();
    let alice = user("tokens-alice@example.com");
    let valid = inner.issue(&alice);
    contracts::macro_tokens(&NotFoundTokens(inner), &valid, &alice);
}

// ---------- Events and Audit ----------

/// Drops `Disconnected` events.
#[derive(Default)]
struct LosesDisconnects(RecordingEvents);

#[async_trait]
impl Events for LosesDisconnects {
    async fn publish(&self, event: Event) {
        if !matches!(event, Event::Disconnected { .. }) {
            self.0.publish(event).await;
        }
    }
}

#[tokio::test]
#[should_panic(expected = "events/in_order")]
async fn events_catches_a_lost_event() {
    let events = LosesDisconnects::default();
    contracts::events(&events, &|| events.0.events()).await;
}

/// Records entries newest first.
#[derive(Default)]
struct NewestFirst(Mutex<Vec<AuditEntry>>);

#[async_trait]
impl Audit for NewestFirst {
    async fn record(&self, entry: AuditEntry) {
        self.0.lock().expect("unpoisoned").insert(0, entry);
    }
}

#[tokio::test]
#[should_panic(expected = "audit/in_order")]
async fn audit_catches_entries_out_of_order() {
    let audit = NewestFirst::default();
    contracts::audit(&audit, &|| audit.0.lock().expect("unpoisoned").clone()).await;
}

// ---------- Clock and Ids ----------

/// Milliseconds instead of seconds.
struct MillisClock;

impl Clock for MillisClock {
    fn now(&self) -> u64 {
        connector_testkit::T0 * 1000
    }
}

#[test]
#[should_panic(expected = "clock/plausible")]
fn clock_catches_milliseconds() {
    contracts::clock(&MillisClock);
}

/// Goes back a second on every read.
struct Backwards(AtomicU64);

impl Clock for Backwards {
    fn now(&self) -> u64 {
        self.0.fetch_sub(1, Ordering::SeqCst)
    }
}

#[test]
#[should_panic(expected = "clock/monotonic")]
fn clock_catches_time_going_back() {
    contracts::clock(&Backwards(AtomicU64::new(connector_testkit::T0)));
}

/// Counts instead of drawing at random.
#[derive(Default)]
struct CountingIds(AtomicU64);

impl CountingIds {
    fn next(&self) -> String {
        format!("{:044}", self.0.fetch_add(1, Ordering::SeqCst))
    }
}

impl Ids for CountingIds {
    fn connection_id(&self) -> ConnectionId {
        ConnectionId(format!("conn_{}", self.next()))
    }

    fn session_id(&self) -> SessionId {
        SessionId(format!("sess_{}", self.next()))
    }

    fn token(&self, _bytes: usize) -> String {
        self.next()
    }
}

#[test]
#[should_panic(expected = "ids/session_ids")]
fn ids_catches_guessable_session_ids() {
    contracts::ids(&CountingIds::default());
}

/// Random, but half as long as asked.
struct ShortTokens(SeededIds);

impl Ids for ShortTokens {
    fn connection_id(&self) -> ConnectionId {
        self.0.connection_id()
    }

    fn session_id(&self) -> SessionId {
        self.0.session_id()
    }

    fn token(&self, bytes: usize) -> String {
        self.0.token(bytes / 2)
    }
}

#[test]
#[should_panic(expected = "ids/tokens")]
fn ids_catches_short_tokens() {
    contracts::ids(&ShortTokens(SeededIds::new(5)));
}
