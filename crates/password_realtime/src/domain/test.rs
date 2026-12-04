use std::sync::Mutex;

use password_events::vault::{ItemsChangedMetadata, PasswordVaultTopicEvent};
use tokio::sync::Notify;

use super::*;

/// Hands out queued hints, then waits forever.
#[derive(Default)]
struct QueuedHints {
    hints: Mutex<Vec<VaultHint>>,
    drained: Notify,
}
impl VaultHintConsumer for QueuedHints {
    async fn recv(&self) -> Result<VaultHint, Report> {
        let next = self.hints.lock().expect("fixture lock").pop();
        match next {
            Some(hint) => Ok(hint),
            None => {
                self.drained.notify_one();
                std::future::pending().await
            }
        }
    }
}

fn items(vault: u128, item: u128) -> VaultHint {
    VaultHint {
        event: PasswordVaultTopicEvent::ItemsChanged(ItemsChangedMetadata {
            vault_id: Uuid::from_u128(vault),
            item_ids: vec![Uuid::from_u128(item)],
        }),
        origin: None,
    }
}

#[tokio::test]
async fn a_subscriber_hears_only_its_own_vault() {
    let consumer = QueuedHints::default();
    // Popped from the end: vault 2's hint first, then vault 1's.
    *consumer.hints.lock().unwrap() = vec![items(1, 10), items(2, 20)];
    let realtime = PasswordVaultRealtime::default();
    let mut first = realtime.subscribe(Uuid::from_u128(1));

    tokio::select! {
        result = realtime.run(&consumer) => panic!("run ended: {result:?}"),
        () = consumer.drained.notified() => {}
    }

    assert_eq!(
        first.recv().await.map(|hint| hint.event),
        Some(items(1, 10).event)
    );
    assert!(first.try_recv().is_err());
}
