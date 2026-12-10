use std::sync::{Arc, Mutex};
use std::time::Duration;

use rootcause::Report;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use super::OrderedAsyncRealtime;
use crate::model::{
    AgentSessionActivitySummarized, AgentSessionId, AgentSessionRenamed, LogAppended,
};
use crate::ports::{AgentSessionQueueChanged, AgentSessionRealtime};

type BlockedSessionGate = (AgentSessionId, Arc<Notify>, Arc<Notify>);

#[derive(Clone, Default)]
struct RecordingGateRealtime {
    delivered: Arc<Mutex<Vec<(AgentSessionId, String)>>>,
    delivered_notify: Arc<Notify>,
    blocked_session: Arc<Mutex<Option<BlockedSessionGate>>>,
}

impl RecordingGateRealtime {
    fn block_session(&self, session: AgentSessionId) -> (Arc<Notify>, Arc<Notify>) {
        let entered = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        *self.blocked_session.lock().unwrap() =
            Some((session, Arc::clone(&entered), Arc::clone(&release)));
        (entered, release)
    }

    async fn wait_for(&self, count: usize) {
        loop {
            let notified = self.delivered_notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.delivered.lock().unwrap().len() >= count {
                return;
            }
            notified.await;
        }
    }

    async fn record(&self, session: AgentSessionId, label: String) {
        let gate = {
            let mut guard = self.blocked_session.lock().unwrap();
            if guard.as_ref().is_some_and(|(id, _, _)| *id == session) {
                guard.take().map(|(_, entered, release)| (entered, release))
            } else {
                None
            }
        };
        if let Some((entered, release)) = gate {
            entered.notify_waiters();
            release.notified().await;
        }
        self.delivered.lock().unwrap().push((session, label));
        self.delivered_notify.notify_waiters();
    }
}

impl AgentSessionRealtime for RecordingGateRealtime {
    async fn publish(&self, event: LogAppended) -> Result<(), Report> {
        self.record(event.agent_session_id, "log".to_owned()).await;
        Ok(())
    }

    async fn publish_updated(&self, session: AgentSessionId) -> Result<(), Report> {
        self.record(session, "updated".to_owned()).await;
        Ok(())
    }

    async fn publish_turn_updated(&self, session: AgentSessionId) -> Result<(), Report> {
        self.record(session, "turn_updated".to_owned()).await;
        Ok(())
    }

    async fn publish_renamed(&self, event: AgentSessionRenamed) -> Result<(), Report> {
        self.record(event.agent_session_id, format!("renamed:{}", event.name))
            .await;
        Ok(())
    }

    async fn publish_activity_summarized(
        &self,
        event: AgentSessionActivitySummarized,
    ) -> Result<(), Report> {
        self.record(event.agent_session_id, "activity".to_owned())
            .await;
        Ok(())
    }

    async fn publish_queue_changed(&self, event: AgentSessionQueueChanged) -> Result<(), Report> {
        self.record(event.agent_session_id, "queue".to_owned())
            .await;
        Ok(())
    }

    async fn publish_changes_updated(&self, session: AgentSessionId) -> Result<(), Report> {
        self.record(session, "changes".to_owned()).await;
        Ok(())
    }
}

fn empty_log(session: AgentSessionId) -> LogAppended {
    LogAppended {
        turn_state: None,
        agent_session_id: session,
        entries: Vec::new(),
    }
}

#[tokio::test]
async fn preserves_strict_fifo_order_per_session_without_blocking_caller() {
    let inner = RecordingGateRealtime::default();
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let realtime = OrderedAsyncRealtime::new(inner.clone(), tasks.clone(), shutdown.clone());

    let session = AgentSessionId::new();
    let (entered, release) = inner.block_session(session);

    // First publish enters inner and blocks on the gate, yet caller returns immediately.
    realtime.publish(empty_log(session)).await.unwrap();
    entered.notified().await;

    // Enqueue subsequent events while the first is still blocked.
    realtime.publish_turn_updated(session).await.unwrap();
    realtime
        .publish_renamed(AgentSessionRenamed {
            agent_session_id: session,
            name: "Done".to_owned(),
        })
        .await
        .unwrap();
    realtime.publish_updated(session).await.unwrap();

    // Nothing has completed yet because the first event holds the FIFO head.
    assert!(inner.delivered.lock().unwrap().is_empty());

    release.notify_waiters();
    inner.wait_for(4).await;

    let labels: Vec<String> = inner
        .delivered
        .lock()
        .unwrap()
        .iter()
        .map(|(_, label)| label.clone())
        .collect();
    assert_eq!(
        labels,
        vec!["log", "turn_updated", "renamed:Done", "updated"]
    );

    shutdown.cancel();
    tasks.close();
    tasks.wait().await;
}

#[tokio::test]
async fn slow_session_does_not_block_other_sessions() {
    let inner = RecordingGateRealtime::default();
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let realtime = OrderedAsyncRealtime::new(inner.clone(), tasks.clone(), shutdown.clone());

    let slow = AgentSessionId::new();
    let fast = AgentSessionId::new();
    let (entered, release) = inner.block_session(slow);

    realtime.publish(empty_log(slow)).await.unwrap();
    entered.notified().await;

    // Fast session completes while slow session is still blocked.
    realtime.publish(empty_log(fast)).await.unwrap();
    inner.wait_for(1).await;
    assert_eq!(inner.delivered.lock().unwrap()[0].0, fast);

    release.notify_waiters();
    inner.wait_for(2).await;

    shutdown.cancel();
    tasks.close();
    tasks.wait().await;
}

#[tokio::test]
async fn drops_excess_events_when_per_session_queue_is_full_without_blocking() {
    let inner = RecordingGateRealtime::default();
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let realtime =
        OrderedAsyncRealtime::new(inner.clone(), tasks.clone(), shutdown.clone()).with_capacity(2);

    let session = AgentSessionId::new();
    let (entered, release) = inner.block_session(session);

    // 1st event is popped by the worker and blocked on the gate.
    realtime.publish(empty_log(session)).await.unwrap();
    entered.notified().await;

    // Next 2 fill the channel; 4th must be dropped without blocking.
    realtime
        .publish_renamed(AgentSessionRenamed {
            agent_session_id: session,
            name: "first".to_owned(),
        })
        .await
        .unwrap();
    realtime
        .publish_renamed(AgentSessionRenamed {
            agent_session_id: session,
            name: "second".to_owned(),
        })
        .await
        .unwrap();
    realtime
        .publish_renamed(AgentSessionRenamed {
            agent_session_id: session,
            name: "dropped".to_owned(),
        })
        .await
        .unwrap();

    release.notify_waiters();
    inner.wait_for(3).await;

    shutdown.cancel();
    tasks.close();
    tasks.wait().await;

    let labels: Vec<String> = inner
        .delivered
        .lock()
        .unwrap()
        .iter()
        .map(|(_, label)| label.clone())
        .collect();
    assert_eq!(labels, vec!["log", "renamed:first", "renamed:second"]);
}

#[tokio::test]
async fn idle_worker_retires_and_respawns_cleanly_on_next_event() {
    tokio::time::pause();
    let inner = RecordingGateRealtime::default();
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let realtime = OrderedAsyncRealtime::new(inner.clone(), tasks.clone(), shutdown.clone())
        .with_idle_timeout(Duration::from_secs(5));

    let session = AgentSessionId::new();
    realtime.publish_updated(session).await.unwrap();
    inner.wait_for(1).await;

    // Advance virtual clock past idle timeout so the worker retires and removes its entry.
    tokio::time::advance(Duration::from_secs(6)).await;
    tasks.close();
    tasks.wait().await;
    assert!(realtime.channels.is_empty());

    // Reopen tracker and ensure the same OrderedAsyncRealtime respawns cleanly.
    tasks.reopen();
    realtime.publish_turn_updated(session).await.unwrap();
    inner.wait_for(2).await;

    shutdown.cancel();
    tasks.close();
    tasks.wait().await;
}

#[tokio::test]
async fn shutdown_drains_queued_events_before_exiting() {
    let inner = RecordingGateRealtime::default();
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let realtime = OrderedAsyncRealtime::new(inner.clone(), tasks.clone(), shutdown.clone());

    let session = AgentSessionId::new();
    let (entered, release) = inner.block_session(session);

    realtime.publish(empty_log(session)).await.unwrap();
    entered.notified().await;
    realtime.publish_turn_updated(session).await.unwrap();
    realtime.publish_updated(session).await.unwrap();

    // Cancel shutdown while 2 events are still queued behind the blocked head.
    shutdown.cancel();
    release.notify_waiters();
    tasks.close();
    tasks.wait().await;

    let labels: Vec<String> = inner
        .delivered
        .lock()
        .unwrap()
        .iter()
        .map(|(_, label)| label.clone())
        .collect();
    assert_eq!(labels, vec!["log", "turn_updated", "updated"]);
}

#[tokio::test]
async fn enqueue_after_shutdown_does_not_spawn_concurrent_worker() {
    let inner = RecordingGateRealtime::default();
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let realtime = OrderedAsyncRealtime::new(inner.clone(), tasks.clone(), shutdown.clone());

    let session = AgentSessionId::new();
    let (entered, release) = inner.block_session(session);

    realtime.publish(empty_log(session)).await.unwrap();
    entered.notified().await;

    // Shut down while the first event is still in flight, then attempt to enqueue
    // another event for the same session. It must not spawn a concurrent worker.
    shutdown.cancel();
    realtime.publish_turn_updated(session).await.unwrap();
    tokio::task::yield_now().await;
    assert!(
        inner.delivered.lock().unwrap().is_empty(),
        "post-shutdown enqueue must not bypass the in-flight worker"
    );

    release.notify_waiters();
    tasks.close();
    tasks.wait().await;

    let labels: Vec<String> = inner
        .delivered
        .lock()
        .unwrap()
        .iter()
        .map(|(_, label)| label.clone())
        .collect();
    assert_eq!(labels, vec!["log"]);
}
