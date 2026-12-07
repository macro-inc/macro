//! What the agent's computer does with its log: read a page, waiting for
//! one when there is none yet, and ack what it handled.

#[cfg(test)]
mod test;

use std::time::Duration;

use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument as _;

use super::error::TeammateEventError;
use super::models::LoggedEvent;
use super::ports::{EventSignals, EventSubscription, TeammateEventLog};

/// The most events one read returns.
pub const PAGE_SIZE: u16 = 100;

/// The longest a read waits for an event.
pub const MAX_WAIT: Duration = Duration::from_secs(30);

/// The agent's computer reading its own log.
pub trait TeammateEventReads: Send + Sync + 'static {
    /// Up to [`PAGE_SIZE`] events after `after` (the last ack when `None`),
    /// oldest first. When there are none, waits up to `wait` (at most
    /// [`MAX_WAIT`]) for one to be committed, then answers what there is.
    fn list(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<u64>,
        wait: Duration,
    ) -> impl Future<Output = Result<Vec<LoggedEvent>, TeammateEventError>> + Send;

    /// Ack every event up to `seq`; returns the acked seq, which an older
    /// ack never lowers.
    fn ack(
        &self,
        agent: &MacroUserIdStr<'_>,
        seq: u64,
    ) -> impl Future<Output = Result<u64, TeammateEventError>> + Send;
}

/// [`TeammateEventReads`] over a log and its commit signals.
pub struct TeammateEventService<Log, Signals> {
    log: Log,
    signals: Signals,
}

impl<Log: TeammateEventLog, Signals: EventSignals> TeammateEventService<Log, Signals> {
    /// Read `log`, waiting on `signals`.
    pub fn new(log: Log, signals: Signals) -> Self {
        Self { log, signals }
    }
}

impl<Log: TeammateEventLog, Signals: EventSignals> TeammateEventReads
    for TeammateEventService<Log, Signals>
{
    async fn list(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<u64>,
        wait: Duration,
    ) -> Result<Vec<LoggedEvent>, TeammateEventError> {
        let wait = wait.min(MAX_WAIT);
        let span = tracing::info_span!(
            "teammate.event.list",
            after = tracing::field::Empty,
            wait_ms = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX),
            waited = tracing::field::Empty,
            count = tracing::field::Empty,
        );
        async {
            // Subscribed before the first read, so an event committed between
            // the read and the wait is still heard.
            let mut subscription = (!wait.is_zero()).then(|| self.signals.subscribe(agent));
            let after = match after {
                Some(after) => after,
                None => self.log.acked_seq(agent).await?,
            };
            tracing::Span::current().record("after", after);
            let mut events = self.log.list_after(agent, after, PAGE_SIZE).await?;
            let waited = subscription.is_some() && events.is_empty();
            tracing::Span::current().record("waited", waited);
            if let Some(subscription) = subscription.as_mut()
                && waited
            {
                let deadline = tokio::time::Instant::now() + wait;
                while events.is_empty()
                    && tokio::time::timeout_at(deadline, subscription.changed())
                        .await
                        .is_ok()
                {
                    events = self.log.list_after(agent, after, PAGE_SIZE).await?;
                }
            }
            tracing::Span::current().record("count", events.len());
            Ok(events)
        }
        .instrument(span)
        .await
    }

    #[tracing::instrument(name = "teammate.event.ack", skip(self, agent), err)]
    async fn ack(&self, agent: &MacroUserIdStr<'_>, seq: u64) -> Result<u64, TeammateEventError> {
        if seq == 0 {
            return self.log.acked_seq(agent).await;
        }
        self.log
            .ack(agent, seq)
            .await?
            .ok_or(TeammateEventError::AckBeyondLog { seq })
    }
}
