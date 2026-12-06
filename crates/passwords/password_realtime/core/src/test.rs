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

/// Hints sent after `run` started listening, as a live topic delivers them.
struct LiveHints {
    listening: Notify,
    hints: tokio::sync::Mutex<tokio::sync::mpsc::UnboundedReceiver<VaultHint>>,
}
impl VaultHintConsumer for LiveHints {
    async fn recv(&self) -> Result<VaultHint, Report> {
        self.listening.notify_one();
        let mut hints = self.hints.lock().await;
        hints
            .recv()
            .await
            .ok_or_else(|| rootcause::report!("hints ended"))
    }
}

#[tokio::test]
async fn a_subscriber_hears_only_its_own_vault() {
    let (send, hints) = tokio::sync::mpsc::unbounded_channel();
    let consumer = LiveHints {
        listening: Notify::new(),
        hints: tokio::sync::Mutex::new(hints),
    };
    let realtime = PasswordVaultRealtime::default();
    let run = realtime.run(&consumer);
    tokio::pin!(run);
    tokio::select! {
        result = &mut run => panic!("run ended: {result:?}"),
        () = consumer.listening.notified() => {}
    }
    let mut first = realtime.subscribe(Uuid::from_u128(1));
    send.send(items(2, 20)).expect("hint");
    send.send(items(1, 10)).expect("hint");

    tokio::select! {
        result = &mut run => panic!("run ended: {result:?}"),
        hint = first.recv() => assert_eq!(hint.map(|hint| hint.event), Some(items(1, 10).event)),
    }
    assert!(first.try_recv().is_err());
}

/// Fails every receive, as a consumer whose topic went away does.
struct FailingHints;
impl VaultHintConsumer for FailingHints {
    async fn recv(&self) -> Result<VaultHint, Report> {
        Err(rootcause::report!("topic unavailable"))
    }
}

#[tokio::test(start_paused = true)]
async fn a_consumer_that_stops_closes_its_subscriptions_so_readers_read_again() {
    let realtime = PasswordVaultRealtime::default();
    let subscription = realtime.subscribe(Uuid::from_u128(1));

    assert!(realtime.run(&FailingHints).await.is_err());

    let (mut receiver, exit) = subscription.into_parts();
    assert!(receiver.recv().await.is_none());
    assert_eq!(exit.await.ok(), Some(broadcast::ExitReason::SenderClosed));
}

#[tokio::test]
async fn a_consumer_that_starts_closes_subscriptions_opened_before_it() {
    let consumer = QueuedHints::default();
    let realtime = PasswordVaultRealtime::default();
    let before = realtime.subscribe(Uuid::from_u128(1));

    tokio::select! {
        result = realtime.run(&consumer) => panic!("run ended: {result:?}"),
        () = consumer.drained.notified() => {}
    }

    let (mut receiver, exit) = before.into_parts();
    assert!(receiver.recv().await.is_none());
    assert_eq!(exit.await.ok(), Some(broadcast::ExitReason::SenderClosed));
}
