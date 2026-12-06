//! One suite per outbound port. Each is generic over the port, so the
//! in-memory adapters here and the production adapters in
//! `connector_outbound` run the same checks. A suite expects a fresh, empty
//! adapter, runs every case, and panics naming the case that failed.

use std::sync::Arc;

use bytes::Bytes;
use connector_core::model::{AuditEntry, Event, MacroUserId, ProviderId};
use connector_core::ports::outbound::{
    Audit, ClientRegistry, Clock, ConnectionRepo, Events, Ids, RefreshLock, Secrets, SessionRepo,
    Transport, UserTokens, Vault,
};
use url::Url;

/// `get` and `list` see only the owner's rows (another user's is `NotFound`);
/// `upsert` keeps the `ConnectionId` of the row with the same (user, provider,
/// account) and makes a new row for a new account; `swap_sealed` succeeds only
/// at the current version and bumps it; `set_status`, `delete`; `expiring`
/// returns only active rows expiring before the bound, oldest first, at most
/// `limit`.
pub async fn connection_repo<R: ConnectionRepo + ?Sized>(repo: &R) {
    let _ = repo;
    todo!("contracts::connection_repo")
}

/// `pending` finds only pending sessions; `finish` wins once and then is
/// `Invalid`; `outcome` is `NotFound` for another user; `set_state` round-trips;
/// `overdue` lists pending sessions past `now`, at most `limit`.
pub async fn session_repo<R: SessionRepo + ?Sized>(repo: &R) {
    let _ = repo;
    todo!("contracts::session_repo")
}

/// Every credential shape round-trips; the sealed bytes contain no secret in
/// the clear; a value sealed for one (user, connection) does not open for
/// another user or another connection; tampered bytes don't open.
pub async fn vault<V: Vault + ?Sized>(vault: &V) {
    let _ = vault;
    todo!("contracts::vault")
}

/// `known` was stored by the caller with a current client (and maybe retired
/// ones): it comes back, and its `Debug` shows no secret; `unknown` is `NotFound`.
pub async fn secrets<S: Secrets + ?Sized>(secrets: &S, known: &ProviderId, unknown: &ProviderId) {
    let _ = (secrets, known, unknown);
    todo!("contracts::secrets")
}

/// Nothing current at first; `put_if_absent` makes the first client current
/// and returns the winner to a later caller; replaced clients stay readable
/// with `get`; issuers don't share clients; concurrent first puts agree.
pub async fn client_registry<R: ClientRegistry + ?Sized>(registry: &R) {
    let _ = registry;
    todo!("contracts::client_registry")
}

/// One holder per connection at a time across concurrent tasks; dropping the
/// guard lets the next in; different connections don't block each other.
pub async fn refresh_lock<L: RefreshLock + 'static>(lock: Arc<L>) {
    let _ = lock;
    todo!("contracts::refresh_lock")
}

/// `valid` names `user`; empty, garbage and altered tokens are refused.
pub fn user_tokens<U: UserTokens + ?Sized>(tokens: &U, valid: &str, user: &MacroUserId) {
    let _ = (tokens, valid, user);
    todo!("contracts::user_tokens")
}

/// Published events arrive, in order, as `published` reads them back.
pub async fn events<E: Events + ?Sized>(events: &E, published: &(dyn Fn() -> Vec<Event> + Sync)) {
    let _ = (events, published);
    todo!("contracts::events")
}

/// Recorded entries arrive, in order, as `recorded` reads them back.
pub async fn audit<A: Audit + ?Sized>(audit: &A, recorded: &(dyn Fn() -> Vec<AuditEntry> + Sync)) {
    let _ = (audit, recorded);
    todo!("contracts::audit")
}

/// Plausible Unix seconds (after 2020) that never go backwards.
pub fn clock<C: Clock + ?Sized>(clock: &C) {
    let _ = clock;
    todo!("contracts::clock")
}

/// Connection and session IDs never repeat over many draws; session IDs and
/// tokens are URL-safe and carry at least the asked-for entropy.
pub fn ids<I: Ids + ?Sized>(ids: &I) {
    let _ = ids;
    todo!("contracts::ids")
}

/// Where a transport suite sends its requests.
pub struct TransportEnv {
    /// Answers 200 with `ok_body`, buffered and streamed alike.
    pub ok: Url,
    /// The body `ok` answers with.
    pub ok_body: Bytes,
    /// Answers 302 with a `Location`: the transport returns the 302 as-is,
    /// never following it.
    pub redirecting: Url,
    /// Each names a private, loopback, link-local or internal address: refused
    /// before anything is sent.
    pub private: Vec<Url>,
}

impl TransportEnv {
    /// Addresses every transport must refuse: loopback, RFC 1918, link-local
    /// (cloud metadata), unspecified, IPv6 loopback and unique-local.
    pub fn private_addresses() -> Vec<Url> {
        todo!("TransportEnv::private_addresses")
    }
}

/// `send` and `stream` deliver `ok`; a redirect comes back unfollowed; every
/// private address is refused.
pub async fn transport<T: Transport + ?Sized>(transport: &T, env: &TransportEnv) {
    let _ = (transport, env);
    todo!("contracts::transport")
}
