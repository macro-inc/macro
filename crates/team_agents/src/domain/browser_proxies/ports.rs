//! What the pool needs: its storage, a cipher for sign-ins, and a prober.

use std::future::Future;

use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::lease::{Assignment, CheckWeight, ComputerPause, NewestEvent, Observation, StaleLease};
use super::models::{
    BrowserNetworkEvent, BrowserNetworkEventReason, CheckRecorded, EncryptedProxyCredentials,
    EventCursor, ExistingProxy, HeldLease, ImportWrite, PoolCounts, ProxyAtGeneration,
    ProxyCredentials, StoredProxy,
};
use std::num::NonZeroU16;

use crate::domain::browser_network::{Host, ProxyUpstream};

/// The pool's storage.
///
/// Every operation that changes a lease or the line runs in one transaction
/// under one pool-wide lock, decides with the database's clock and the
/// pool's decisions ([`super::lease`]) and only reads and writes itself, so
/// replicas serve the line strictly first come first served and never act
/// on a read another one has since changed. Every change of a lease writes a
/// [`BrowserNetworkEvent`] for its agent in that transaction, stamped with
/// the database's clock: a lease taken (`leased` with its country, or
/// `moved` with the reason when the agent's previous lease ended for `bad`,
/// `lapsed` or `country` with nothing in between), one ended (`released`,
/// with why), and `direct` (`none_free`) when an agent gets in line and no
/// proxy serves it in the same transaction, once per wait.
///
/// The line: an agent without a lease waits, keeping its place
/// (`waiting_since`) however long it is away, but is served only while its
/// computer asks ([`LEASE_STALE_AFTER`](super::LEASE_STALE_AFTER)). Each
/// waiter in turn gets a healthy, unexpired proxy in its country if one is
/// free, preferring the last one it held, else any free one; serving stops
/// when no proxy or no asking waiter is left.
pub trait BrowserProxyStore: Send + Sync + 'static {
    /// Storage failure.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The agent (on its team, with its team) whose computer's browser
    /// network key hashes to `key_hash`; `None` for any other.
    fn computer_for_key(
        &self,
        key_hash: crate::domain::browser_network::key::BrowserNetworkKeyHash,
    ) -> impl Future<Output = Result<Option<super::ComputerCaller>, Self::Err>> + Send;

    /// Renew `agent`'s lease without the pool's lock when nothing else can
    /// change: it is fresh ([`LeaseAge::Fresh`](super::lease::LeaseAge)),
    /// usable and in its preferred country. `None` otherwise, for
    /// [`settle`](Self::settle).
    fn renew_kept(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<HeldLease>, Self::Err>> + Send;

    /// `agent`'s computer asks for its network: lapse expired proxies, note
    /// that it asked, end its lease if
    /// [`renewal_verdict`](super::lease::renewal_verdict) says so for
    /// `pause` (its computer's state now), put it in line if it has no
    /// lease, serve the line, then move it to a free proxy in its preferred
    /// country if it leases one elsewhere (the line was served first, so no
    /// waiter is owed that proxy). Its lease afterwards, renewed, if any.
    fn settle(
        &self,
        agent: &MacroUserIdStr<'_>,
        pause: ComputerPause,
    ) -> impl Future<Output = Result<Option<HeldLease>, Self::Err>> + Send;

    /// `agent`'s computer says how its browser runs on the lease `on` (the
    /// proxy and generation it fell back from or runs on; `None` for a
    /// fallback before it held any): write the event
    /// [`observation_event`](super::lease::observation_event) decides (a
    /// fallback once per id, with its id), in one transaction with the
    /// agent's row locked, and only while `agent` still holds `on`: one
    /// about a lease it lost (it moved, or the lease ended) writes nothing.
    /// The event written, if any.
    fn record_observation(
        &self,
        agent: &MacroUserIdStr<'_>,
        on: Option<(Uuid, i64)>,
        observation: Observation,
    ) -> impl Future<Output = Result<Option<NewestEvent>, Self::Err>> + Send;

    /// The healthy, unexpired proxy `agent` leases, if any, without changing
    /// anything.
    fn lease_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<ProxyAtGeneration>, Self::Err>> + Send;

    /// Serve the whole line. Returns who got which proxy.
    fn assign_waiting(&self) -> impl Future<Output = Result<Vec<Assignment>, Self::Err>> + Send;

    /// Leases not renewed for [`LEASE_STALE_AFTER`](super::LEASE_STALE_AFTER).
    fn stale_leases(&self) -> impl Future<Output = Result<Vec<StaleLease>, Self::Err>> + Send;

    /// End `lease` for `reason` if it is unchanged (same holder, generation
    /// and last renewal), so a renewal that raced the sweep keeps it. The
    /// agent isn't put in line: its computer asks again. True if it ended.
    fn release_stale(
        &self,
        lease: &StaleLease,
        reason: BrowserNetworkEventReason,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// The proxy at `host:port`, whatever its status.
    fn find(
        &self,
        host: &Host,
        port: NonZeroU16,
    ) -> impl Future<Output = Result<Option<ExistingProxy>, Self::Err>> + Send;

    /// Add a proxy; false if one is already at its `host:port`.
    fn add(&self, proxy: &StoredProxy) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Replace a proxy's scheme, sign-in, country and expiry if it is still
    /// at `generation`, making it healthy with no failures counted at the
    /// next generation. Its lease stays; the computer's next renewal sees
    /// the new generation. False if it changed meanwhile.
    fn replace(
        &self,
        proxy: &StoredProxy,
        generation: i64,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Apply an import's writes in one change, all or none: each conditional
    /// on the generation the import read, then serve the line. `None` if any
    /// lost a race (nothing is written; read again); else who got which
    /// proxy.
    fn apply_import(
        &self,
        writes: &[ImportWrite],
    ) -> impl Future<Output = Result<Option<Vec<Assignment>>, Self::Err>> + Send;

    /// Make bad proxy `proxy_id` healthy again, with no failures counted, at
    /// the next generation, if it is still bad at `generation`. False if it
    /// changed meanwhile.
    fn revive(
        &self,
        proxy_id: Uuid,
        generation: i64,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Claim up to `limit` healthy or bad, unexpired proxies due a check (not
    /// checked for [`CHECK_EVERY`](super::CHECK_EVERY)), marking them
    /// checked now, so no other replica checks them this interval.
    fn claim_due_checks(
        &self,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<ProxyAtGeneration>, Self::Err>> + Send;

    /// Record a check of `proxy_id` started at `generation` (and, for a
    /// check its holder asked for, while `holder` still leases it); it
    /// doesn't count once the proxy moved on. What
    /// [`judge_check`](super::lease::judge_check) decides is written: a
    /// pass clears its failures (or revives a bad proxy), a failure counts
    /// one, and going bad ends its lease, puts that agent in line and
    /// serves the line.
    fn record_check(
        &self,
        proxy_id: Uuid,
        generation: i64,
        holder: Option<&MacroUserIdStr<'_>>,
        passed: bool,
        weight: CheckWeight,
    ) -> impl Future<Output = Result<CheckRecorded, Self::Err>> + Send;

    /// Mark healthy proxies past their expiry lapsed, ending their leases,
    /// putting those agents in line and serving the line. How many lapsed.
    fn lapse(&self) -> impl Future<Output = Result<u32, Self::Err>> + Send;

    /// The pool's counts.
    fn counts(&self) -> impl Future<Output = Result<PoolCounts, Self::Err>> + Send;

    /// `agent`'s events, newest first, before `before`, at most `limit`.
    fn events(
        &self,
        agent: &MacroUserIdStr<'_>,
        before: Option<EventCursor>,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<BrowserNetworkEvent>, Self::Err>> + Send;
}

/// Encrypts and decrypts proxies' sign-ins, each bound to its proxy.
pub trait ProxyCredentialsCipher: Send + Sync + 'static {
    /// KMS or encoding failure; says nothing of the plaintext.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Encrypt `credentials` for `proxy_id`.
    fn encrypt(
        &self,
        proxy_id: Uuid,
        credentials: &ProxyCredentials,
    ) -> impl Future<Output = Result<EncryptedProxyCredentials, Self::Err>> + Send;

    /// Decrypt `proxy_id`'s sign-in.
    fn decrypt(
        &self,
        proxy_id: Uuid,
        encrypted: &EncryptedProxyCredentials,
    ) -> impl Future<Output = Result<ProxyCredentials, Self::Err>> + Send;
}

/// What a probe of a proxy found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display)]
#[strum(serialize_all = "snake_case")]
pub enum ProbeVerdict {
    /// The tunnel reached the gateway.
    Passed,
    /// The tunnel failed while the gateway answers directly.
    Failed,
    /// The gateway can't be reached directly either: nothing is learned of
    /// the proxy, and nothing is recorded.
    Inconclusive,
}

/// Checks a proxy from Macro's side.
pub trait ProxyProber: Send + Sync + 'static {
    /// Whether a tunnel through `upstream` reaches Macro's gateway, or
    /// inconclusive when the gateway can't be reached without it either.
    /// Bounded in time.
    fn probe(&self, upstream: &ProxyUpstream) -> impl Future<Output = ProbeVerdict> + Send;
}
