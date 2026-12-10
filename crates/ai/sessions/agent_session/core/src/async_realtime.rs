//! Non-blocking per-session ordered delivery for [`AgentSessionRealtime`].
//!
//! Log writes and ACP handshake frames must stay durable before the session
//! actor advances, but pushing live updates over HTTP to `connection-gateway`
//! or to Redis is best-effort by port contract and must never stall the ACP
//! protocol loop. [`OrderedAsyncRealtime`] hands each session a bounded FIFO
//! background queue so:
//!
//! - calls on the actor path return immediately after enqueuing,
//! - frames and turn-state updates for the same session still deliver strictly
//!   in order,
//! - one slow session never stalls any other session, and
//! - idle session workers clean up automatically with zero memory leak.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use dashmap::DashMap;
use dashmap::mapref::entry::Entry;
use rootcause::Report;
use tokio::sync::mpsc;
use tokio::sync::mpsc::error::TrySendError;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tracing::Instrument as _;

use crate::model::{
    AgentSessionActivitySummarized, AgentSessionId, AgentSessionRenamed, LogAppended,
};
use crate::ports::{AgentSessionQueueChanged, AgentSessionRealtime};

#[cfg(test)]
mod test;

/// Default bounded queue depth per active session before best-effort drops.
const DEFAULT_SESSION_QUEUE_CAPACITY: usize = 256;

/// How long an idle per-session delivery worker waits before retiring its
/// channel entry.
const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(60);

/// Wraps an [`AgentSessionRealtime`] implementation with per-session FIFO
/// background workers so callers never block on downstream realtime I/O.
#[derive(Clone)]
pub struct OrderedAsyncRealtime<Inner> {
    inner: Inner,
    channels: Arc<DashMap<AgentSessionId, SessionChannel>>,
    next_worker_id: Arc<AtomicU64>,
    tasks: TaskTracker,
    shutdown: CancellationToken,
    capacity: usize,
    idle_timeout: Duration,
}

struct SessionChannel {
    worker_id: u64,
    tx: mpsc::Sender<QueuedWork>,
}

struct QueuedWork {
    event: RealtimeEvent,
    span: tracing::Span,
}

enum RealtimeEvent {
    Log(LogAppended),
    Updated(AgentSessionId),
    TurnUpdated(AgentSessionId),
    Renamed(AgentSessionRenamed),
    ActivitySummarized(AgentSessionActivitySummarized),
    QueueChanged(AgentSessionQueueChanged),
    ChangesUpdated(AgentSessionId),
}

impl RealtimeEvent {
    const fn kind(&self) -> &'static str {
        match self {
            Self::Log(_) => "log",
            Self::Updated(_) => "updated",
            Self::TurnUpdated(_) => "turn_updated",
            Self::Renamed(_) => "renamed",
            Self::ActivitySummarized(_) => "activity_summarized",
            Self::QueueChanged(_) => "queue_changed",
            Self::ChangesUpdated(_) => "changes_updated",
        }
    }

    fn session_id(&self) -> AgentSessionId {
        match self {
            Self::Log(event) => event.agent_session_id,
            Self::Updated(session) | Self::TurnUpdated(session) | Self::ChangesUpdated(session) => {
                *session
            }
            Self::Renamed(event) => event.agent_session_id,
            Self::ActivitySummarized(event) => event.agent_session_id,
            Self::QueueChanged(event) => event.agent_session_id,
        }
    }
}

impl<Inner> OrderedAsyncRealtime<Inner> {
    /// Deliver events through `inner` on per-session FIFO tasks tracked by
    /// `tasks` and drained when `shutdown` is cancelled.
    pub fn new(inner: Inner, tasks: TaskTracker, shutdown: CancellationToken) -> Self {
        Self {
            inner,
            channels: Arc::new(DashMap::new()),
            next_worker_id: Arc::new(AtomicU64::new(1)),
            tasks,
            shutdown,
            capacity: DEFAULT_SESSION_QUEUE_CAPACITY,
            idle_timeout: DEFAULT_IDLE_TIMEOUT,
        }
    }

    /// Override per-session queue capacity (clamped to at least `1`).
    #[must_use]
    pub fn with_capacity(mut self, capacity: usize) -> Self {
        self.capacity = capacity.max(1);
        self
    }

    /// Override idle worker retirement timeout.
    #[must_use]
    pub fn with_idle_timeout(mut self, idle_timeout: Duration) -> Self {
        self.idle_timeout = idle_timeout;
        self
    }
}

impl<Inner> OrderedAsyncRealtime<Inner>
where
    Inner: AgentSessionRealtime + Clone + Send + Sync + 'static,
{
    fn enqueue(&self, event: RealtimeEvent) {
        if self.shutdown.is_cancelled() {
            return;
        }
        let session = event.session_id();
        let kind = event.kind();
        // Created synchronously so the child span captures the caller's trace
        // context without keeping the caller's span open across async I/O.
        let span = tracing::info_span!(
            "agent.session.realtime.deliver",
            agent.session.id = %session,
            agent.realtime.kind = kind,
        );
        let mut work = QueuedWork { event, span };

        // Fast path: hold the shard read guard across `try_send` so an idle
        // worker taking the exclusive shard lock can never observe an empty
        // queue while an enqueue is still in flight.
        if let Some(channel) = self.channels.get(&session) {
            match channel.tx.try_send(work) {
                Ok(()) => return,
                Err(TrySendError::Full(_)) => {
                    tracing::warn!(
                        agent.session.id = %session,
                        agent.realtime.kind = kind,
                        queue_capacity = self.capacity,
                        "dropping agent session realtime event: per-session queue is full"
                    );
                    return;
                }
                Err(TrySendError::Closed(returned)) => {
                    drop(channel);
                    work = returned;
                }
            }
        }

        let spawn = {
            match self.channels.entry(session) {
                Entry::Occupied(mut occupied) => match occupied.get().tx.try_send(work) {
                    Ok(()) => None,
                    Err(TrySendError::Full(_)) => {
                        tracing::warn!(
                            agent.session.id = %session,
                            agent.realtime.kind = kind,
                            queue_capacity = self.capacity,
                            "dropping agent session realtime event: per-session queue is full"
                        );
                        None
                    }
                    Err(TrySendError::Closed(returned)) => {
                        if self.shutdown.is_cancelled() {
                            None
                        } else {
                            let worker_id = self.next_worker_id.fetch_add(1, Ordering::Relaxed);
                            let (tx, rx) = mpsc::channel(self.capacity);
                            let _ = tx.try_send(returned);
                            occupied.insert(SessionChannel { worker_id, tx });
                            Some((worker_id, rx))
                        }
                    }
                },
                Entry::Vacant(vacant) => {
                    if self.shutdown.is_cancelled() {
                        None
                    } else {
                        let worker_id = self.next_worker_id.fetch_add(1, Ordering::Relaxed);
                        let (tx, rx) = mpsc::channel(self.capacity);
                        let _ = tx.try_send(work);
                        vacant.insert(SessionChannel { worker_id, tx });
                        Some((worker_id, rx))
                    }
                }
            }
        };

        if let Some((worker_id, rx)) = spawn {
            let inner = self.inner.clone();
            let channels = Arc::clone(&self.channels);
            let shutdown = self.shutdown.clone();
            let idle_timeout = self.idle_timeout;
            self.tasks.spawn(run_session_worker(
                inner,
                channels,
                session,
                worker_id,
                rx,
                shutdown,
                idle_timeout,
            ));
        }
    }
}

async fn run_session_worker<Inner>(
    inner: Inner,
    channels: Arc<DashMap<AgentSessionId, SessionChannel>>,
    session: AgentSessionId,
    worker_id: u64,
    mut rx: mpsc::Receiver<QueuedWork>,
    shutdown: CancellationToken,
    idle_timeout: Duration,
) where
    Inner: AgentSessionRealtime,
{
    loop {
        tokio::select! {
            biased;
            () = shutdown.cancelled() => {
                // Detach under the exclusive shard lock, close the receiver,
                // then drain everything already queued in FIFO order.
                if let Entry::Occupied(occupied) = channels.entry(session)
                    && occupied.get().worker_id == worker_id
                {
                    occupied.remove();
                }
                rx.close();
                while let Some(work) = rx.recv().await {
                    dispatch(&inner, work).await;
                }
                break;
            }
            maybe_work = rx.recv() => match maybe_work {
                Some(work) => dispatch(&inner, work).await,
                None => {
                    if let Entry::Occupied(occupied) = channels.entry(session)
                        && occupied.get().worker_id == worker_id
                    {
                        occupied.remove();
                    }
                    break;
                }
            },
            () = tokio::time::sleep(idle_timeout) => {
                let should_exit = match channels.entry(session) {
                    Entry::Occupied(occupied) if occupied.get().worker_id == worker_id => {
                        if rx.is_empty() {
                            occupied.remove();
                            true
                        } else {
                            false
                        }
                    }
                    _ => true,
                };
                if should_exit {
                    break;
                }
            }
        }
    }
}

async fn dispatch<Inner: AgentSessionRealtime>(inner: &Inner, work: QueuedWork) {
    let session = work.event.session_id();
    let kind = work.event.kind();
    let result = async {
        match work.event {
            RealtimeEvent::Log(event) => inner.publish(event).await,
            RealtimeEvent::Updated(id) => inner.publish_updated(id).await,
            RealtimeEvent::TurnUpdated(id) => inner.publish_turn_updated(id).await,
            RealtimeEvent::Renamed(event) => inner.publish_renamed(event).await,
            RealtimeEvent::ActivitySummarized(event) => {
                inner.publish_activity_summarized(event).await
            }
            RealtimeEvent::QueueChanged(event) => inner.publish_queue_changed(event).await,
            RealtimeEvent::ChangesUpdated(id) => inner.publish_changes_updated(id).await,
        }
    }
    .instrument(work.span)
    .await;
    if let Err(error) = result {
        tracing::error!(
            error = ?error,
            agent.session.id = %session,
            agent.realtime.kind = kind,
            "failed to deliver agent session realtime event"
        );
    }
}

impl<Inner> AgentSessionRealtime for OrderedAsyncRealtime<Inner>
where
    Inner: AgentSessionRealtime + Clone + Send + Sync + 'static,
{
    async fn publish(&self, event: LogAppended) -> Result<(), Report> {
        self.enqueue(RealtimeEvent::Log(event));
        Ok(())
    }

    async fn publish_updated(&self, session: AgentSessionId) -> Result<(), Report> {
        self.enqueue(RealtimeEvent::Updated(session));
        Ok(())
    }

    async fn publish_turn_updated(&self, session: AgentSessionId) -> Result<(), Report> {
        self.enqueue(RealtimeEvent::TurnUpdated(session));
        Ok(())
    }

    async fn publish_renamed(&self, event: AgentSessionRenamed) -> Result<(), Report> {
        self.enqueue(RealtimeEvent::Renamed(event));
        Ok(())
    }

    async fn publish_activity_summarized(
        &self,
        event: AgentSessionActivitySummarized,
    ) -> Result<(), Report> {
        self.enqueue(RealtimeEvent::ActivitySummarized(event));
        Ok(())
    }

    async fn publish_queue_changed(&self, event: AgentSessionQueueChanged) -> Result<(), Report> {
        self.enqueue(RealtimeEvent::QueueChanged(event));
        Ok(())
    }

    async fn publish_changes_updated(&self, session: AgentSessionId) -> Result<(), Report> {
        self.enqueue(RealtimeEvent::ChangesUpdated(session));
        Ok(())
    }
}
