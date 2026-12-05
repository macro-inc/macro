#![deny(missing_docs)]
//! Part of `password_realtime`: the fan-out service and the port it reads hints from.
//!
//! Live fan-out of `macro.password_vault` hints to subscribers on this
//! process, keyed by vault. Hints carry ids only and grant nothing: the
//! GraphQL subscription re-reads each id as its subscriber through the
//! `passwords` service. No composition root; starts no tasks itself.

#[cfg(test)]
mod test;

use std::{
    future::Future,
    num::NonZeroUsize,
    sync::{PoisonError, RwLock},
    time::Duration,
};

use broadcast::{BroadcastManager, BroadcastSubscription, GlobalSpawner};
use password_events::vault::PasswordVaultTopicEvent;
use rootcause::prelude::{Report, ResultExt as _};
use tokio_retry::{Retry, strategy::ExponentialBackoff};
use uuid::Uuid;

/// Hints retained per vault channel for subscribers that fall behind.
const BROADCAST_BUFFER_CAPACITY: NonZeroUsize = NonZeroUsize::new(64).unwrap();
/// Hints a subscriber may hold before it is closed as slow; it then refetches.
/// An import publishes one hint per 25-item batch, so this covers a burst of
/// several thousand imported items before a reader falls behind.
const SUBSCRIBER_BUFFER_CAPACITY: NonZeroUsize = NonZeroUsize::new(256).unwrap();
/// Consecutive failed receives before `run` returns for its supervisor.
const MAX_RECEIVE_ATTEMPTS: usize = 5;

fn receive_retry_strategy() -> impl Iterator<Item = Duration> {
    ExponentialBackoff::from_millis(2)
        .factor(500)
        .take(MAX_RECEIVE_ATTEMPTS - 1)
}

/// One hint and the trace of the write that published it, so delivery can
/// link back to the mutation across the Kafka hop.
#[derive(Clone, Debug)]
pub struct VaultHint {
    /// What changed, ids only.
    pub event: PasswordVaultTopicEvent,
    /// The publishing span, when the record carried a valid trace context.
    pub origin: Option<opentelemetry::trace::SpanContext>,
}

/// The source of vault hints published after this process started.
pub trait VaultHintConsumer: Send + Sync {
    /// The next hint. Cancel-safe.
    fn recv(&self) -> impl Future<Output = Result<VaultHint, Report>> + Send;
}

/// Subscriptions to one vault's hints. Object-safe (`Arc<dyn VaultHints>`)
/// so GraphQL request data holds it without the consumer's type.
pub trait VaultHints: Send + Sync {
    /// Hints for `vault` from now on. The subscription closes with a reason
    /// when it falls behind; the reader then re-reads the vault.
    fn subscribe(&self, vault: Uuid) -> BroadcastSubscription<VaultHint>;
}

type Broadcasts = BroadcastManager<GlobalSpawner, Uuid, VaultHint>;

fn broadcasts() -> Broadcasts {
    BroadcastManager::new(GlobalSpawner, BROADCAST_BUFFER_CAPACITY)
}

/// Distributes consumed hints to this process's subscribers. It holds no
/// consumer, so it exists (and subscriptions open) even while the consumer
/// cannot be built yet; `run` takes the consumer.
pub struct PasswordVaultRealtime {
    /// Replaced whenever hints may have been missed, which closes every
    /// subscription on the old one so its reader resubscribes and re-reads.
    broadcasts: RwLock<Broadcasts>,
}

impl Default for PasswordVaultRealtime {
    fn default() -> Self {
        Self {
            broadcasts: RwLock::new(broadcasts()),
        }
    }
}

impl PasswordVaultRealtime {
    /// Receive and distribute hints from `consumer` until receiving fails
    /// five times in a row; run it in a supervised task that restarts it. A
    /// hint for a vault nobody here watches is dropped.
    ///
    /// A consumer reads from the end of the topic, so hints published while
    /// none ran are never heard. Every subscription open when `run` starts or
    /// stops is closed, so its reader resubscribes and reads the vault again.
    pub async fn run(&self, consumer: &impl VaultHintConsumer) -> Result<(), Report> {
        self.close_subscriptions();
        let result = self.distribute(consumer).await;
        self.close_subscriptions();
        result
    }

    async fn distribute(&self, consumer: &impl VaultHintConsumer) -> Result<(), Report> {
        loop {
            let hint = Retry::start(receive_retry_strategy(), || consumer.recv())
                .await
                .context(format!(
                    "failed to receive a password vault hint after {MAX_RECEIVE_ATTEMPTS} attempts"
                ))?;
            let vault = hint.event.vault_id();
            let delivered = self
                .broadcasts
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .publish(&vault, hint)
                .unwrap_or(0);
            tracing::trace!(vault_id = %vault, delivered, "distributed password vault hint");
        }
    }

    /// Close every open subscription: dropping the old fan-out ends each
    /// one with `SenderClosed`.
    fn close_subscriptions(&self) {
        let closed = std::mem::replace(
            &mut *self
                .broadcasts
                .write()
                .unwrap_or_else(PoisonError::into_inner),
            broadcasts(),
        );
        drop(closed);
    }
}

impl VaultHints for PasswordVaultRealtime {
    fn subscribe(&self, vault: Uuid) -> BroadcastSubscription<VaultHint> {
        self.broadcasts
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .subscribe(vault, SUBSCRIBER_BUFFER_CAPACITY)
    }
}
