use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use tokio::sync::{Notify, watch};
use uuid::Uuid;

use super::*;
use crate::domain::event::{MessagePosted, TeammateEvent};

/// A log in memory that announces every read.
#[derive(Default)]
struct FakeLog {
    events: Mutex<Vec<LoggedEvent>>,
    acked: Mutex<u64>,
    read: Notify,
}

impl TeammateEventLog for Arc<FakeLog> {
    async fn acked_seq(&self, _agent: &MacroUserIdStr<'_>) -> Result<u64, TeammateEventError> {
        Ok(*self.acked.lock().unwrap())
    }

    async fn list_after(
        &self,
        _agent: &MacroUserIdStr<'_>,
        after: u64,
        limit: u16,
    ) -> Result<Vec<LoggedEvent>, TeammateEventError> {
        let events = self
            .events
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event.seq > after)
            .take(usize::from(limit))
            .cloned()
            .collect();
        self.read.notify_one();
        Ok(events)
    }

    async fn ack(
        &self,
        _agent: &MacroUserIdStr<'_>,
        seq: u64,
    ) -> Result<Option<u64>, TeammateEventError> {
        let issued = u64::try_from(self.events.lock().unwrap().len()).unwrap();
        if seq > issued {
            return Ok(None);
        }
        let mut acked = self.acked.lock().unwrap();
        *acked = (*acked).max(seq);
        Ok(Some(*acked))
    }
}

/// Commits announced by bumping a counter.
struct FakeSignals(watch::Sender<u64>);

impl EventSignals for FakeSignals {
    type Subscription = watch::Receiver<u64>;

    fn subscribe(&self, _agent: &MacroUserIdStr<'_>) -> watch::Receiver<u64> {
        self.0.subscribe()
    }
}

impl EventSubscription for watch::Receiver<u64> {
    async fn changed(&mut self) {
        if watch::Receiver::changed(self).await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

fn logged(seq: u64, occurred_at: DateTime<Utc>) -> LoggedEvent {
    LoggedEvent {
        id: Uuid::from_u128(u128::from(seq)),
        seq,
        event: TeammateEvent::MessagePosted(MessagePosted {
            channel_id: Uuid::from_u128(1),
            message_id: Uuid::from_u128(u128::from(seq)),
        }),
        traceparent: None,
        occurred_at,
    }
}

fn ada() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ada@example.com".to_owned()).unwrap()
}

#[tokio::test(start_paused = true)]
async fn a_read_with_nothing_new_waits_at_most_thirty_seconds() {
    let log = Arc::new(FakeLog::default());
    let (signals, _) = watch::channel(0);
    let service = TeammateEventService::new(Arc::clone(&log), FakeSignals(signals));

    let started = tokio::time::Instant::now();
    let events = service
        .list(&ada(), Some(0), Duration::from_secs(600))
        .await
        .unwrap();
    assert!(events.is_empty());
    assert_eq!(started.elapsed(), MAX_WAIT);

    let started = tokio::time::Instant::now();
    let events = service.list(&ada(), Some(0), Duration::ZERO).await.unwrap();
    assert!(events.is_empty());
    assert_eq!(started.elapsed(), Duration::ZERO);
}

#[tokio::test(start_paused = true)]
async fn a_waiting_read_answers_as_soon_as_an_event_commits() {
    let log = Arc::new(FakeLog::default());
    let (signals, _) = watch::channel(0);
    let commits = signals.clone();
    let service = Arc::new(TeammateEventService::new(
        Arc::clone(&log),
        FakeSignals(signals),
    ));

    let first_read = log.read.notified();
    let reading = tokio::spawn({
        let service = Arc::clone(&service);
        async move {
            service
                .list(&ada(), Some(0), Duration::from_secs(30))
                .await
                .unwrap()
        }
    });
    first_read.await;
    let at = Utc::now();
    log.events.lock().unwrap().push(logged(1, at));
    commits.send_modify(|count| *count += 1);

    let started = tokio::time::Instant::now();
    assert_eq!(reading.await.unwrap(), vec![logged(1, at)]);
    assert!(started.elapsed() < MAX_WAIT);
}

#[tokio::test]
async fn a_read_without_a_cursor_starts_after_the_last_ack_and_acks_only_issued_seqs() {
    let log = Arc::new(FakeLog::default());
    let at = Utc::now();
    log.events
        .lock()
        .unwrap()
        .extend([logged(1, at), logged(2, at), logged(3, at)]);
    let (signals, _) = watch::channel(0);
    let service = TeammateEventService::new(Arc::clone(&log), FakeSignals(signals));

    assert_eq!(service.ack(&ada(), 2).await.unwrap(), 2);
    assert_eq!(service.ack(&ada(), 1).await.unwrap(), 2, "never moves back");
    assert_eq!(service.ack(&ada(), 0).await.unwrap(), 2);
    assert!(matches!(
        service.ack(&ada(), 4).await,
        Err(TeammateEventError::AckBeyondLog { seq: 4 })
    ));
    assert_eq!(
        service.list(&ada(), None, Duration::ZERO).await.unwrap(),
        vec![logged(3, at)]
    );
    assert_eq!(
        service.list(&ada(), Some(0), Duration::ZERO).await.unwrap(),
        vec![logged(1, at), logged(2, at), logged(3, at)]
    );
}
