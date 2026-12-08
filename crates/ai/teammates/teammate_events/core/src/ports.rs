//! Ports: emitting inside a producer's transaction, reading and acking the
//! log, and hearing that an agent's log grew.

use macro_user_id::user_id::MacroUserIdStr;

use super::error::TeammateEventError;
use super::event::TeammateEvent;
use super::models::{DedupeKey, Emitted, LoggedEvent};

/// Transaction-aware producer port: the caller supplies the transaction
/// that changes its own state, so the event commits or rolls back with it.
pub trait TeammateEventWriter<Transaction>: Send + Sync {
    /// Log `event` for `agent` inside `transaction`: once per `dedupe_key`,
    /// coalesced and capped by its policy. When the kind wakes, the same
    /// transaction asks for the agent's computer to wake. `traceparent` is
    /// the producer's W3C context, kept with the event and the wake request.
    fn emit(
        &self,
        transaction: &mut Transaction,
        agent: &MacroUserIdStr<'_>,
        event: &TeammateEvent,
        dedupe_key: &DedupeKey,
        traceparent: Option<&str>,
    ) -> impl Future<Output = Result<Emitted, TeammateEventError>> + Send;
}

/// Reading and acking an agent's log.
pub trait TeammateEventLog: Send + Sync + 'static {
    /// The seq every event up to which the agent's computer has acked; 0
    /// before any ack.
    fn acked_seq(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<u64, TeammateEventError>> + Send;

    /// Up to `limit` events after `after`, oldest first.
    fn list_after(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: u64,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<LoggedEvent>, TeammateEventError>> + Send;

    /// Record that the computer handled every event up to `seq`; an older
    /// ack never moves the cursor back. Returns the acked seq, or `None`
    /// when `seq` was never handed out.
    fn ack(
        &self,
        agent: &MacroUserIdStr<'_>,
        seq: u64,
    ) -> impl Future<Output = Result<Option<u64>, TeammateEventError>> + Send;
}

/// Hears that events were committed to an agent's log.
pub trait EventSignals: Send + Sync + 'static {
    /// A subscription to one agent's log.
    type Subscription: EventSubscription;

    /// Subscribe to `agent`'s log. Events committed after this call are
    /// heard by the subscription.
    fn subscribe(&self, agent: &MacroUserIdStr<'_>) -> Self::Subscription;
}

/// One agent's log, subscribed.
pub trait EventSubscription: Send {
    /// Resolves once an event may have been committed to the agent's log
    /// since the subscription or the previous call. May resolve spuriously.
    fn changed(&mut self) -> impl Future<Output = ()> + Send;
}
