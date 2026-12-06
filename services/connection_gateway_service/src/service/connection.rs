use crate::{
    constants::{
        CONNECTION_CLEANUP_CONCURRENCY, GATEWAY_HEARD_OF_CAPACITY, ORPHAN_PRUNE_LIMIT_PER_SEND,
    },
    model::{
        connection::{Connection, StoredConnectionEntity},
        message::{Message, OutgoingMessage, record_span_error, uuid_field},
        tracking::{EntityConnection, UserEntityConnection},
    },
    service::{
        gateway_registry::{Lease, RegistrySnapshot, bounded},
        orphan_pruner::{self, OrphanLedger, OrphanPruner, QueuedOrphan},
    },
};
use anyhow::Result;
use async_trait::async_trait;
use connection_gateway_models::fanout::GatewayId;
use dashmap::DashMap;
use futures::{StreamExt, stream};
use model_entity::Entity;
use rootcause::compat::IntoRootcause as _;
use std::{
    collections::HashSet,
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::{
    sync::{
        mpsc::{self, Sender},
        watch,
    },
    task::AbortHandle,
};
use tokio_util::{
    sync::{CancellationToken, WaitForCancellationFutureOwned},
    task::TaskTracker,
};
use tracing::Instrument;

#[cfg(test)]
pub(crate) mod fake;
#[cfg(test)]
mod test;

#[async_trait]
pub trait ConnectionRepo: Send + Sync {
    /// Inserts a new [StoredConnectionEntity] into storage
    async fn insert_connection_entry(
        &self,
        connection: UserEntityConnection<'_>,
    ) -> anyhow::Result<StoredConnectionEntity>;

    /// Get a list of [StoredConnectionEntity] by an entity type and id
    /// Multiple connections can be associated with an entity
    async fn get_entries_by_entity(
        &self,
        entity: &Entity<'_>,
    ) -> anyhow::Result<Vec<StoredConnectionEntity>>;

    /// Gets all entries for a given `connection_id`
    async fn get_entries_by_connection_id(
        &self,
        connection_id: &str,
    ) -> anyhow::Result<Vec<StoredConnectionEntity>>;

    /// Gets a connection by a connection_id
    /// This returns the top level connection item for a user
    /// so it would return a #user#<user_id> with connection_id
    async fn get_connection(&self, connection_id: &str) -> anyhow::Result<StoredConnectionEntity>;

    async fn get_entry_for_connection_entity(
        &self,
        entity: EntityConnection<'_>,
    ) -> anyhow::Result<Option<StoredConnectionEntity>>;

    /// Deletes all [StoredConnectionEntity] entries for a given `connection_id`
    async fn remove_all_entries_for_by_connection_id(
        &self,
        connection_id: &str,
    ) -> anyhow::Result<()>;

    /// Deletes a [StoredConnectionEntity] from the database
    async fn remove_entity(&self, entity: &EntityConnection<'_>) -> anyhow::Result<()>;

    /// Deletes `entry`, a row whose gateway instance is gone, unless it has
    /// been replaced or pinged since it was read.
    async fn remove_orphaned_entry(
        &self,
        entry: &StoredConnectionEntity,
    ) -> anyhow::Result<OrphanRemoval>;

    /// Updates the last_ping timestamp for a given connection entity, or
    /// returns `None` when there is no entry for it
    async fn update_last_entity_ping(
        &self,
        entity: &EntityConnection<'_>,
        timestamp: u64,
    ) -> anyhow::Result<Option<StoredConnectionEntity>>;

    /// Updates the last_ping timestamp for a given top level connection
    async fn update_user_connection_last_ping(
        &self,
        connection_id: &str,
        user: &str,
        timestamp: u64,
    ) -> anyhow::Result<()>;
}

/// Why [ConnectionManager::add_connection] did not take a socket.
#[derive(Debug, thiserror::Error)]
pub enum AddConnectionError {
    /// This instance's lease has expired: it takes no socket while it exits.
    #[error("gateway lease expired; not taking new connections")]
    LeaseExpired,
    /// The socket's row write failed or went unconfirmed: one whose response
    /// was lost may still have landed. The socket has been let go.
    #[error("connection row write failed or went unconfirmed: {0}")]
    Persistence(rootcause::Report),
}

/// What became of a message offered to a connection's outbound queue.
#[derive(Debug, PartialEq, Eq)]
pub enum SendOutcome {
    /// The message is queued for the connection's forwarder to write.
    Queued,
    /// The connection would not take the message, so it was dropped.
    Dropped,
}

/// What became of the delete of a row a dead instance left behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrphanRemoval {
    Deleted,
    /// The row was gone, replaced or pinged since it was read, so it was
    /// left alone.
    Superseded,
}

/// Rows no socket on this instance holds, split by whether a dead instance
/// left them behind.
pub struct Partitioned<'e> {
    pub orphaned: Vec<&'e StoredConnectionEntity>,
    pub live: Vec<&'e StoredConnectionEntity>,
    /// Whether the registry snapshot was recent enough to judge by. When it
    /// is not, every row is live.
    pub snapshot_fresh: bool,
}

/// What dropping every connection did.
#[derive(Debug, Default)]
pub struct DroppedConnections {
    pub dropped: usize,
    /// Connections whose rows were not deleted: they name this instance and
    /// are judged with it.
    pub undeleted: usize,
    /// The first failed delete, or the timeout that cut the deletes short.
    pub error: Option<anyhow::Error>,
}

/// Records on a socket's row-delete span how the delete ended, once, when
/// dropped: `cancelled` unless it finished, as when the exit sweep's timeout
/// cuts it short.
struct DeleteOutcome {
    span: tracing::Span,
    outcome: &'static str,
}

impl DeleteOutcome {
    fn new(span: tracing::Span) -> Self {
        Self {
            span,
            outcome: "cancelled",
        }
    }

    fn finished(&mut self, result: &Result<()>) {
        self.outcome = match result {
            Ok(()) => "deleted",
            Err(error) => {
                record_span_error(&self.span, error);
                "failed"
            }
        };
    }
}

impl Drop for DeleteOutcome {
    fn drop(&mut self) {
        self.span.record("outcome", self.outcome);
    }
}

#[derive(Clone)]
pub struct ConnectionManager {
    pub connections: Arc<DashMap<String, Connection>>,
    pub connection_count: Arc<AtomicUsize>,
    pub persistence: Arc<dyn ConnectionRepo>,
    /// The gateway registry as last read, which tells a row another instance
    /// holds from one a dead instance left behind.
    registry_snapshot: Arc<watch::Sender<RegistrySnapshot>>,
    /// Feeds the orphan pruner, once an instance that serves sockets starts
    /// it. A manager that only reads rows never does.
    orphan_queue: Arc<OnceLock<mpsc::Sender<QueuedOrphan>>>,
    /// Orphaned rows queued or recently tried, so sends queue each once.
    orphan_ledger: Arc<OrphanLedger>,
    /// This instance's hold on its sockets, which its heartbeat renews.
    lease: Arc<Lease>,
    /// Instances rows name that the registry snapshot neither held nor
    /// judged dead, for the next registry read to watch.
    heard_of: Arc<Mutex<HashSet<GatewayId>>>,
}

impl ConnectionManager {
    pub fn new(persistence: impl ConnectionRepo + 'static) -> Self {
        tracing::info!("creating new connection manager");
        Self::with_repo(Arc::new(persistence))
    }

    pub(crate) fn with_repo(persistence: Arc<dyn ConnectionRepo>) -> Self {
        Self {
            connections: Arc::new(DashMap::new()),
            connection_count: Arc::new(AtomicUsize::new(0)),
            persistence,
            registry_snapshot: Arc::new(watch::Sender::new(RegistrySnapshot::default())),
            orphan_queue: Arc::new(OnceLock::new()),
            orphan_ledger: Arc::new(OrphanLedger::default()),
            lease: Arc::new(Lease::default()),
            heard_of: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    /// Replaces the gateway registry snapshot sends judge rows by.
    pub fn publish_registry_snapshot(&self, snapshot: RegistrySnapshot) {
        self.registry_snapshot.send_replace(snapshot);
    }

    /// Splits `entries`, rows no socket on this instance holds, into the ones
    /// a dead instance left behind and the rest. Instances the rows name
    /// that the snapshot does not know are noted for the next registry read.
    pub fn partition_orphaned<'e>(
        &self,
        entries: Vec<&'e StoredConnectionEntity>,
    ) -> Partitioned<'e> {
        let mut unknown: Vec<GatewayId> = Vec::new();
        let partitioned = {
            let snapshot = self.registry_snapshot.borrow();
            let liveness = snapshot.liveness();
            let (orphaned, live): (Vec<_>, Vec<_>) = entries
                .into_iter()
                .partition(|entry| liveness.is_orphaned(entry));
            if liveness.is_fresh() {
                unknown.extend(
                    live.iter()
                        .filter_map(|entry| snapshot.unknown_gateway(entry))
                        .cloned(),
                );
            }
            Partitioned {
                orphaned,
                live,
                snapshot_fresh: liveness.is_fresh(),
            }
        };
        if !unknown.is_empty() {
            let mut heard_of = self.heard_of.lock().unwrap_or_else(PoisonError::into_inner);
            for gateway in unknown {
                if heard_of.len() >= GATEWAY_HEARD_OF_CAPACITY {
                    break;
                }
                heard_of.insert(gateway);
            }
        }
        partitioned
    }

    /// The instances noted by [Self::partition_orphaned] since the last call.
    pub(crate) fn take_heard_of(&self) -> HashSet<GatewayId> {
        std::mem::take(&mut *self.heard_of.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Starts deleting the orphaned rows sends queue, on `tracker` until
    /// `shutdown`. Only an instance that serves sockets starts it; a second
    /// call does nothing.
    pub fn start_orphan_pruner(&self, tracker: &TaskTracker, shutdown: CancellationToken) {
        self.orphan_queue.get_or_init(|| {
            let pruner = OrphanPruner::new(
                Arc::clone(&self.persistence),
                self.registry_snapshot.subscribe(),
                Arc::clone(&self.orphan_ledger),
            );
            orphan_pruner::spawn(pruner, tracker, shutdown)
        });
    }

    /// Hands up to [ORPHAN_PRUNE_LIMIT_PER_SEND] of `entries` to the orphan
    /// pruner without waiting, and returns how many it took: none before it
    /// starts or while its queue is full, and none it holds already or tried
    /// moments ago. A row it did not take is skipped all the same, and
    /// queued by a later send.
    pub fn queue_orphaned_entries(&self, entries: &[&StoredConnectionEntity]) -> usize {
        let Some(queue) = self.orphan_queue.get() else {
            return 0;
        };
        let queued_by = orphan_pruner::current_span_context();
        self.orphan_ledger
            .queue(entries, ORPHAN_PRUNE_LIMIT_PER_SEND, |entry| {
                queue
                    .try_send(QueuedOrphan::new(entry.clone(), queued_by.clone()))
                    .is_ok()
            })
    }

    /// Whether this instance takes new sockets: only while its heartbeat is
    /// current.
    pub fn is_accepting(&self) -> bool {
        self.lease.holds()
    }

    /// Resolves once this instance's lease has expired and it has let its
    /// sockets go, when it must exit.
    pub fn lapsed(&self) -> WaitForCancellationFutureOwned {
        self.lease.lapsed()
    }

    pub(crate) fn lease(&self) -> &Lease {
        &self.lease
    }

    /// Drops every connection this instance holds: closes every socket
    /// first, so their clients reconnect at once, then deletes their rows,
    /// all within one [crate::constants::BACKGROUND_CALL_TIMEOUT].
    pub(crate) async fn drop_all_connections(&self) -> DroppedConnections {
        let ids: Vec<String> = self
            .connections
            .iter()
            .map(|connection| connection.key().clone())
            .collect();
        for id in &ids {
            self.close_socket(id);
        }

        let dropped = ids.len();
        let mut deleted = 0;
        let mut first_error = None;
        let finished = bounded(async {
            // Owned ids and repository: a closure over borrowed ones makes
            // the heartbeat's future fail its `Send` bound.
            let mut deletes = stream::iter(ids)
                .map(|id| {
                    let persistence = Arc::clone(&self.persistence);
                    let span = tracing::info_span!(
                        "connection_gateway.delete_connection_rows",
                        connection.id = uuid_field(&id),
                        outcome = tracing::field::Empty,
                        otel.status_code = tracing::field::Empty,
                        otel.status_description = tracing::field::Empty,
                    );
                    let mut outcome = DeleteOutcome::new(span.clone());
                    async move {
                        let result = persistence
                            .remove_all_entries_for_by_connection_id(&id)
                            .await;
                        outcome.finished(&result);
                        result
                    }
                    .instrument(span)
                })
                .buffer_unordered(CONNECTION_CLEANUP_CONCURRENCY);
            while let Some(result) = deletes.next().await {
                match result {
                    Ok(()) => deleted += 1,
                    Err(error) => {
                        first_error.get_or_insert(error);
                    }
                }
            }
            Ok(())
        })
        .await;
        DroppedConnections {
            dropped,
            undeleted: dropped - deleted,
            error: first_error.or(finished.err()),
        }
    }

    /// Takes the connection out of this instance and aborts the task writing
    /// to its socket, which closes it. Leaves its rows.
    fn close_socket(&self, connection_id: &str) {
        // Removing twice is the normal case, not an edge one: a refused send
        // removes the connection and aborts its forwarder, and the socket
        // handler removes it again when it sees that task end. Taking the
        // entry out is the one step that cannot happen twice, so it is what
        // the count and the abort hang off - `fetch_sub` on a count already
        // at zero wraps to `usize::MAX`.
        if let Some((_, connection)) = self.connections.remove(connection_id) {
            self.connection_count.fetch_sub(1, Ordering::SeqCst);
            // Killing the task that forwards messages to the websocket.
            if !connection.abort_handle.is_finished() {
                connection.abort_handle.abort();
            }
        }
    }

    /// Checks wether or not a given connection_id exists in the connection manager
    /// A connection_id might still exists in the database, but it is not handled by this instance
    /// of the connection manager.
    pub fn has_connection(&self, id: &str) -> bool {
        self.connections.contains_key(id)
    }

    /// Initiate a new connection for a user
    /// A connection represents a users activity in a single tab/session
    /// A connection_id is unique to a user, but it can be shared across multiple
    /// connection_entities that are associated with the same user.
    pub async fn add_connection(
        &self,
        connection: UserEntityConnection<'_>,
        sender: Sender<OutgoingMessage>,
        abort_handle: AbortHandle,
    ) -> Result<(), AddConnectionError> {
        if self
            .connections
            .contains_key(connection.extra.connection_id.as_ref())
        {
            tracing::warn!("connection already exists for connection id");
            return Ok(());
        }
        self.connections.insert(
            connection.extra.connection_id.to_string(),
            Connection {
                sender,
                abort_handle,
            },
        );
        self.connection_count
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        // A socket taken after the lease expired could outlive the verdict
        // peers reach on this instance's rows. Checked once the connection
        // is in the map, not before: the sweep expires the lease and then
        // lists the map, so it either finds this connection or this check
        // finds the lease expired. A check before the insert could pass, the
        // sweep run, and the insert land after it unseen.
        if !self.lease.holds() {
            self.close_socket(connection.extra.connection_id.as_ref());
            return Err(AddConnectionError::LeaseExpired);
        }

        let connection_id = connection.extra.connection_id.to_string();
        if let Err(error) = self.persistence.insert_connection_entry(connection).await {
            // Its handler returns without its own teardown, so a socket left
            // here would keep its slot, its count and its forwarder until the
            // exit. A write that landed unconfirmed leaves a row naming this
            // instance with no socket behind it: sends relay to it until
            // peers judge this instance dead, and a send that then judges it
            // orphaned skips it and may queue it for pruning.
            self.close_socket(&connection_id);
            return Err(AddConnectionError::Persistence(error.into_rootcause()));
        }

        Ok(())
    }

    /// Adds a new connection entity associated with a user connection
    /// A connection entity can represetn a users activity on a document, chat, channel etc...
    #[tracing::instrument(err, skip(self))]
    pub async fn add_connection_entity(
        &self,
        connection_entity: UserEntityConnection<'_>,
    ) -> Result<()> {
        self.persistence
            .insert_connection_entry(connection_entity)
            .await?;

        Ok(())
    }

    /// Removes all associated connection entities for the given connection id
    /// IMPORTANT: this removes all entities associated with the connection_id
    /// and not just a specific entity like document, chat, channel activity.
    pub async fn remove_connection(&self, connection_id: &str) -> Result<()> {
        self.close_socket(connection_id);

        // Once the lease has expired, the eviction pass tries to delete the
        // rows of the sockets this instance holds when it starts, with
        // bounded concurrency. Rows it fails to delete or never reaches, such
        // as those of a socket that closed between expiry and the pass, are
        // left to later sends, which may queue them for pruning once peers
        // judge this instance dead: this keeps every closing socket from
        // sending its own delete at once.
        if !self.lease.holds() {
            return Ok(());
        }

        // Unconditional: a connection this instance never held still has rows
        // to clear, and the delete is idempotent.
        self.persistence
            .remove_all_entries_for_by_connection_id(connection_id)
            .await?;

        Ok(())
    }

    /// Removes an individual entity associated with a connection_id and entity
    /// The actual connection_id associated with the user is not removed
    /// Just the single instance of the entity associated with a document, chat, channel etc...
    #[tracing::instrument(err, skip(self))]
    pub async fn remove_connection_entity(&self, entity: &EntityConnection<'_>) -> Result<()> {
        self.persistence.remove_entity(entity).await?;

        Ok(())
    }

    /// Updates the last_ping timestamp for a given connection entity
    /// This also propogates to the last_ping timestamp for the top level user connection
    ///
    /// A ping for an entity with no entry re-creates it: the client is still
    /// watching, so a lost `open` (a failed write, a row cleared under a live
    /// connection) must not hide the user until they reopen the entity.
    #[tracing::instrument(err, skip(self))]
    pub async fn refresh_connection_entity(
        &self,
        connection_entity: UserEntityConnection<'_>,
    ) -> Result<()> {
        let updated_timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let connection_id = connection_entity.extra.connection_id.to_string();
        let user_id = connection_entity.user_id.to_string();

        let refreshed = self
            .persistence
            .update_last_entity_ping(&connection_entity.extra, updated_timestamp)
            .await?;
        if refreshed.is_none() {
            tracing::warn!(
                connection_id = %connection_id,
                entity_type = %connection_entity.extra.extra.entity_type,
                entity_id = %connection_entity.extra.extra.entity_id,
                "ping for an untracked entity; re-creating its entry"
            );
            self.persistence
                .insert_connection_entry(connection_entity)
                .await?;
        }

        self.persistence
            .update_user_connection_last_ping(&connection_id, &user_id, updated_timestamp)
            .await?;

        Ok(())
    }

    /// Offers a message to a connection's outbound queue, and drops the
    /// connection if it will not take it.
    ///
    /// Never waits. The queue is this connection's alone but the callers are
    /// everyone, so a consumer that has stopped draining must cost them
    /// nothing: waiting for capacity here is indistinguishable from being
    /// down to whoever is publishing, and a publisher holding its own
    /// deadline fails the work behind the send rather than the one delivery.
    ///
    /// A full queue is not a slow consumer, it is a consumer already a whole
    /// queue behind, so it is treated the same as a closed one: the
    /// connection goes, which also aborts the forwarder that stopped
    /// draining, and the client reconnects. That is the designed way to shed
    /// a client that stopped reading, not a failed send, so it is reported as
    /// [SendOutcome::Dropped] rather than an error.
    #[tracing::instrument(
        name = "connection_gateway.queue_send",
        err,
        skip(self, id, message),
        fields(
            connection.id = id,
            connection.queue.observed_depth = tracing::field::Empty,
            connection.queue.max_capacity = tracing::field::Empty,
            connection.dropped = tracing::field::Empty,
        )
    )]
    pub async fn send_message(&self, id: &str, message: Message) -> Result<SendOutcome> {
        let sender = match self.connections.get(id) {
            Some(connection) => connection.sender.clone(),
            None => anyhow::bail!("connection not found"),
        };

        let remaining_capacity = sender.capacity();
        let max_capacity = sender.max_capacity();
        let depth = max_capacity.saturating_sub(remaining_capacity);
        let span = tracing::Span::current();
        span.record("connection.queue.observed_depth", depth as u64);
        span.record("connection.queue.max_capacity", max_capacity as u64);

        if let Err(err) = sender.try_send(OutgoingMessage::Message(message)) {
            span.record("connection.dropped", true);
            tracing::warn!(
                error = %err,
                connection.id = id,
                connection.queue.observed_depth = depth,
                connection.queue.max_capacity = max_capacity,
                "websocket outbound queue would not take a message; dropping the connection"
            );
            self.remove_connection(id).await?;
            return Ok(SendOutcome::Dropped);
        }

        Ok(SendOutcome::Queued)
    }

    /// Send a raw binary frame to a connection held by this instance.
    pub async fn send_binary(&self, id: &str, bytes: Vec<u8>) -> Result<()> {
        let sender = match self.connections.get(id) {
            Some(connection) => connection.sender.clone(),
            None => anyhow::bail!("connection not found"),
        };

        if let Err(err) = sender.try_send(OutgoingMessage::Binary(bytes)) {
            self.remove_connection(id).await?;
            anyhow::bail!("failed to send binary message: {}", err);
        }

        Ok(())
    }

    pub fn get_entries_by_entity<'a>(
        &'a self,
        entity: &'a Entity<'a>,
    ) -> impl Future<Output = Result<Vec<StoredConnectionEntity>>> + 'a {
        self.persistence.get_entries_by_entity(entity)
    }
}
