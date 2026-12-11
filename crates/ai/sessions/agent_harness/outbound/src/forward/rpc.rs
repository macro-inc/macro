//! Replica-addressed `macro_rpc` mTLS gRPC implementation of [`CommandForwarder`].

use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use agent_harness_core::error::{HarnessError, Result};
use agent_harness_core::model::{CommandOutcome, HarnessCommand};
use agent_harness_core::ports::{CommandForwarder, CommandTarget};
use agent_harness_rpc::client::{AgentHarnessRpcClient, DEFAULT_TIMEOUT};
use agent_harness_rpc::{AgentHarnessRpcError, CommandForwarding as _, ForwardCommandRequest};
use agent_session_core::model::{AgentSessionId, ReplicaAddress, ReplicaId};
use agent_session_core::ports::REPLICA_STALE_AFTER;
use dashmap::DashMap;
use harness_id::HarnessId;
use macro_rpc::tls::InternalRpcCredentials;
use sqlx::PgPool;

use super::RedisCommandForwarder;
use super::address::{PeerAddressPolicy, validate_peer_address};
use super::codec::{encode_command, outcome_from_rpc, rpc_error_to_harness, target_to_rpc};

/// Maximum number of cached peer mTLS HTTP/2 channels held at once.
pub(crate) const MAX_CACHED_PEERS: usize = 64;

/// A live, non-draining peer replica resolved for command forwarding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPeer {
    /// The peer's replica identity.
    pub replica: ReplicaId,
    /// The peer's advertised `https://<private-ip>:<port>` RPC URL, or `None`
    /// for a pre-rollout replica that has not yet advertised one during a
    /// rolling deploy.
    pub address: Option<ReplicaAddress>,
}

/// Resolves the live peer replica and RPC address for a [`CommandTarget`].
pub trait PeerResolver: Send + Sync + 'static {
    /// Look up a specific live, non-draining replica.
    ///
    /// Returns `Ok(None)` when the replica does not exist, has gone stale, or
    /// is draining.
    fn resolve_replica(
        &self,
        replica: ReplicaId,
    ) -> impl Future<Output = std::result::Result<Option<ResolvedPeer>, rootcause::Report>> + Send;

    /// Look up the live, non-draining replica currently holding a runtime
    /// socket for `harness`.
    ///
    /// Returns `Ok(None)` when no live, non-draining replica holds an active
    /// lease for `harness`.
    fn resolve_harness(
        &self,
        harness: HarnessId,
    ) -> impl Future<Output = std::result::Result<Option<ResolvedPeer>, rootcause::Report>> + Send;
}

/// Postgres-backed [`PeerResolver`] reading `harness_replica` and
/// `harness_runtime_connection`.
#[derive(Clone)]
pub struct PgPeerResolver {
    pool: PgPool,
}

impl PgPeerResolver {
    /// Build a Postgres peer resolver over `pool`.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl PeerResolver for PgPeerResolver {
    async fn resolve_replica(
        &self,
        replica: ReplicaId,
    ) -> std::result::Result<Option<ResolvedPeer>, rootcause::Report> {
        let row = sqlx::query!(
            r#"
            SELECT id, address
            FROM harness_replica
            WHERE id = $1
              AND last_heartbeat_at > now() - make_interval(secs => $2)
              AND draining_at IS NULL
            "#,
            replica.as_uuid(),
            REPLICA_STALE_AFTER.as_secs_f64(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| rootcause::report!("resolve peer replica {replica}: {error}"))?;

        Ok(row.map(|row| ResolvedPeer {
            replica: ReplicaId::from_uuid(row.id),
            address: row.address.map(ReplicaAddress::new),
        }))
    }

    async fn resolve_harness(
        &self,
        harness: HarnessId,
    ) -> std::result::Result<Option<ResolvedPeer>, rootcause::Report> {
        let row = sqlx::query!(
            r#"
            SELECT c.replica_id, r.address
            FROM harness_runtime_connection c
            JOIN harness_replica r ON r.id = c.replica_id
            WHERE c.harness_id = $1
              AND c.lease_expires_at > now()
              AND r.last_heartbeat_at > now() - make_interval(secs => $2)
              AND r.draining_at IS NULL
            ORDER BY c.connected_at DESC, c.id DESC
            LIMIT 1
            "#,
            harness.as_uuid(),
            REPLICA_STALE_AFTER.as_secs_f64(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| rootcause::report!("resolve harness holder {harness}: {error}"))?;

        Ok(row.map(|row| ResolvedPeer {
            replica: ReplicaId::from_uuid(row.replica_id),
            address: row.address.map(ReplicaAddress::new),
        }))
    }
}

/// Forwards harness commands directly to peer replicas over `macro_rpc` mTLS
/// gRPC, caching HTTP/2 channels per validated peer `SocketAddr`.
///
/// Only when a live peer's `harness_replica.address` is `NULL` (a pre-rollout
/// replica during a rolling deploy) does this optionally fall back to the
/// legacy Redis command bus. Any peer with an advertised address always uses
/// direct mTLS gRPC and propagates real RPC errors without falling back.
#[derive(Clone)]
pub struct RpcCommandForwarder<Peers, Fallback = RedisCommandForwarder> {
    own_replica: ReplicaId,
    own_address: Option<SocketAddr>,
    peers: Peers,
    credentials: InternalRpcCredentials,
    peer_identity: String,
    address_policy: PeerAddressPolicy,
    timeout: Duration,
    clients: Arc<DashMap<SocketAddr, AgentHarnessRpcClient>>,
    legacy_fallback: Option<Fallback>,
}

impl<Peers, Fallback> RpcCommandForwarder<Peers, Fallback> {
    /// Build an mTLS gRPC command forwarder with no legacy Redis fallback.
    #[must_use]
    pub fn new(
        own_replica: ReplicaId,
        own_address: Option<SocketAddr>,
        peers: Peers,
        credentials: InternalRpcCredentials,
        peer_identity: impl Into<String>,
        address_policy: PeerAddressPolicy,
    ) -> Self {
        Self {
            own_replica,
            own_address,
            peers,
            credentials,
            peer_identity: peer_identity.into(),
            address_policy,
            timeout: DEFAULT_TIMEOUT,
            clients: Arc::new(DashMap::new()),
            legacy_fallback: None,
        }
    }

    /// Attach a legacy Redis fallback strictly for pre-rollout peers whose
    /// `harness_replica.address` is `NULL` during a rolling deploy.
    ///
    /// Remove once one dev + prod rolling deploy completes and every live
    /// replica advertises its `:8449` mTLS gRPC address.
    #[must_use]
    pub fn with_legacy_fallback(mut self, fallback: Fallback) -> Self {
        self.legacy_fallback = Some(fallback);
        self
    }

    /// Override the per-RPC deadline (defaults to [`DEFAULT_TIMEOUT`]).
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub(crate) fn client_for(&self, addr: SocketAddr, url: &str) -> Result<AgentHarnessRpcClient> {
        if let Some(existing) = self.clients.get(&addr) {
            return Ok(existing.clone());
        }
        let client = AgentHarnessRpcClient::connect(url, &self.peer_identity, &self.credentials)
            .map_err(|error| {
                HarnessError::Forward(
                    rootcause::report!("build peer rpc client for {addr}: {error}").into_dynamic(),
                )
            })?
            .with_timeout(self.timeout);
        // Extract the victim key in its own statement so DashMap's Iter (and
        // its shard RwLockReadGuard) drops at the semicolon before remove()
        // acquires a write lock on the same shard (preventing self-deadlock).
        let evict = (self.clients.len() >= MAX_CACHED_PEERS)
            .then(|| self.clients.iter().next().map(|entry| *entry.key()))
            .flatten();
        if let Some(evict) = evict {
            self.clients.remove(&evict);
        }
        self.clients.insert(addr, client.clone());
        Ok(client)
    }

    /// Number of currently cached peer clients (for tests and diagnostics).
    #[must_use]
    pub fn cached_peer_count(&self) -> usize {
        self.clients.len()
    }
}

impl<Peers, Fallback> CommandForwarder for RpcCommandForwarder<Peers, Fallback>
where
    Peers: PeerResolver,
    Fallback: CommandForwarder,
{
    #[tracing::instrument(
        name = "harness.command.forward",
        skip(self, command),
        fields(
            agent.session.id = %session,
            agent.command.target = ?target,
            peer.replica = tracing::field::Empty,
        )
    )]
    async fn forward(
        &self,
        session: AgentSessionId,
        command: HarnessCommand,
        target: CommandTarget,
    ) -> Result<CommandOutcome> {
        if matches!(target, CommandTarget::Replica(replica) if replica == self.own_replica) {
            return Err(HarnessError::NotOwner(session));
        }

        let resolved = match target {
            CommandTarget::Replica(replica) => match self
                .peers
                .resolve_replica(replica)
                .await
                .map_err(HarnessError::Forward)?
            {
                Some(peer) => peer,
                // Target replica is stale or draining; let the caller re-read ownership once.
                None => return Err(HarnessError::NotOwner(session)),
            },
            CommandTarget::Harness(harness) => match self
                .peers
                .resolve_harness(harness)
                .await
                .map_err(HarnessError::Forward)?
            {
                Some(peer) => peer,
                None => return Err(HarnessError::Disconnected(session)),
            },
        };

        tracing::Span::current().record("peer.replica", tracing::field::display(resolved.replica));

        // Guard against self-dial loops if ownership moved back to this replica.
        if resolved.replica == self.own_replica {
            return Err(HarnessError::NotOwner(session));
        }

        let Some(raw_address) = resolved.address else {
            // Rolling-deploy compatibility: only pre-rollout replicas have NULL address.
            // Remove after 1 dev + prod rolling deploy completes.
            tracing::warn!(
                %session,
                peer = %resolved.replica,
                ?target,
                "peer replica has no rpc address; using legacy redis fallback during rolling deploy"
            );
            if let Some(fallback) = &self.legacy_fallback {
                return fallback.forward(session, command, target).await;
            }
            return Err(HarnessError::Forward(
                rootcause::report!(
                    "peer replica {} has no advertised rpc address",
                    resolved.replica
                )
                .into_dynamic(),
            ));
        };

        let validated =
            validate_peer_address(raw_address.as_str(), self.address_policy).map_err(|error| {
                HarnessError::Forward(
                    rootcause::report!(
                        "refusing to dial invalid peer address for replica {}: {error}",
                        resolved.replica
                    )
                    .into_dynamic(),
                )
            })?;

        if self.own_address == Some(validated.socket_addr()) {
            return Err(HarnessError::NotOwner(session));
        }

        let envelope = encode_command(&command)?;
        let client = self.client_for(validated.socket_addr(), validated.as_url())?;
        let request = ForwardCommandRequest {
            request_id: macro_uuid::Uuid::new_v4(),
            session_id: session,
            target: target_to_rpc(target),
            command: envelope,
        };

        match client.forward_command(request).await {
            Ok(outcome) => Ok(outcome_from_rpc(outcome)),
            Err(error) => {
                // Evict broken/stale transport channels so the next forward reconnects cleanly.
                if !matches!(error, AgentHarnessRpcError::Service { .. }) {
                    self.clients.remove(&validated.socket_addr());
                }
                Err(rpc_error_to_harness(session, error))
            }
        }
    }
}
