//! The fan-out service and the port it reads hints from.

#[cfg(test)]
mod test;

use std::{future::Future, num::NonZeroUsize, time::Duration};

use broadcast::{BroadcastManager, BroadcastSubscription, GlobalSpawner};
use password_events::vault::PasswordVaultTopicEvent;
use rootcause::prelude::{Report, ResultExt as _};
use tokio_retry::{Retry, strategy::ExponentialBackoff};
use uuid::Uuid;

/// Hints retained per vault channel for subscribers that fall behind.
const BROADCAST_BUFFER_CAPACITY: NonZeroUsize = NonZeroUsize::new(64).unwrap();
/// Hints a subscriber may hold before it is closed as slow; it then refetches.
const SUBSCRIBER_BUFFER_CAPACITY: NonZeroUsize = NonZeroUsize::new(64).unwrap();
/// Consecutive failed receives before `run` returns for its supervisor.
const MAX_RECEIVE_ATTEMPTS: usize = 5;

fn receive_retry_strategy() -> impl Iterator<Item = Duration> {
    ExponentialBackoff::from_millis(2)
        .factor(500)
        .take(MAX_RECEIVE_ATTEMPTS - 1)
}

/// The source of vault hints published after this process started.
pub trait VaultHintConsumer: Send + Sync {
    /// The next hint. Cancel-safe.
    fn recv(&self) -> impl Future<Output = Result<PasswordVaultTopicEvent, Report>> + Send;
}

/// Subscriptions to one vault's hints. Object-safe (`Arc<dyn VaultHints>`)
/// so GraphQL request data holds it without the consumer's type.
pub trait VaultHints: Send + Sync {
    /// Hints for `vault` from now on. The subscription closes with a reason
    /// when it falls behind; the reader then re-reads the vault.
    fn subscribe(&self, vault: Uuid) -> BroadcastSubscription<PasswordVaultTopicEvent>;
}

/// Distributes consumed hints to this process's subscribers.
pub struct PasswordVaultRealtime<Consumer> {
    consumer: Consumer,
    broadcasts: BroadcastManager<GlobalSpawner, Uuid, PasswordVaultTopicEvent>,
}

impl<Consumer: VaultHintConsumer> PasswordVaultRealtime<Consumer> {
    /// A service reading hints from `consumer`.
    pub fn new(consumer: Consumer) -> Self {
        Self {
            consumer,
            broadcasts: BroadcastManager::new(GlobalSpawner, BROADCAST_BUFFER_CAPACITY),
        }
    }

    /// Receive and distribute hints until receiving fails five times in a
    /// row; run it in a supervised task that restarts it. A hint for a vault
    /// nobody here watches is dropped.
    pub async fn run(&self) -> Result<(), Report> {
        loop {
            let hint = Retry::start(receive_retry_strategy(), || self.consumer.recv())
                .await
                .context(format!(
                    "failed to receive a password vault hint after {MAX_RECEIVE_ATTEMPTS} attempts"
                ))?;
            let vault = hint.vault_id();
            let delivered = self.broadcasts.publish(&vault, hint).unwrap_or(0);
            tracing::trace!(vault_id = %vault, delivered, "distributed password vault hint");
        }
    }
}

impl<Consumer: VaultHintConsumer> VaultHints for PasswordVaultRealtime<Consumer> {
    fn subscribe(&self, vault: Uuid) -> BroadcastSubscription<PasswordVaultTopicEvent> {
        self.broadcasts.subscribe(vault, SUBSCRIBER_BUFFER_CAPACITY)
    }
}
