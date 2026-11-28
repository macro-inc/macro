//! Translate agent-trigger broker events into the work this daemon serves.
//!
//! Pure event vocabulary, split out so it can be tested without a live stream
//! or harness - the same shape as the harness service's own Kafka inbound.

use agent_session::domain::model::AgentSessionId;
use agent_trigger::domain::broker_events::{
    AgentSessionRequestedEvent, AgentTriggerEventName, AgentTriggerTopicEvent,
    NewAgentSessionEvent, OpeningMention, SessionMessage,
};
use agent_trigger::domain::task_assignment::assignment_instructions;
use bot_id::BotId;
use macro_event_broker::Event;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use strum::IntoEnumIterator as _;
use trigger_context::{TriggerContext, TriggerOrigin};
use webhook::domain::models::WebhookFilter;

#[cfg(test)]
pub(crate) mod test;

/// What one trigger event asks this daemon to do.
///
/// Pure translation from the event vocabulary, split out so it can be tested
/// without HTTP or a live service - the same shape as the harness service's
/// own Kafka inbound.
#[derive(Debug, Clone, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum TriggerWork {
    /// Open a session for a mention, serve it, and forward the mention as
    /// its first prompt.
    OpenAndPrompt {
        /// Update the bot response reserved by a task assignment.
        reuse_origin_message: bool,
        /// The mentioned agent the session runs for. One harness serves many
        /// agents, so the daemon must name the bot when creating the session.
        bot: BotId,
        /// Who asked; owns the session and authors the prompt.
        sender: MacroUserIdStr<'static>,
        /// Channel or document the mention was posted in.
        parent: messages::domain::models::MessageParent,
        /// Thread the mention roots.
        thread_id: Uuid,
        /// The mentioning message.
        message_id: Uuid,
        /// The mention's text: the first prompt, and the announcement quote.
        content: String,
        /// Why the agent was called, forwarded with the prompt.
        context: Option<TriggerContext>,
        /// What opened the session, copied onto its create request.
        origin: Box<TriggerOrigin>,
    },
    /// Open a session somebody asked for from the composer, under the id
    /// they are waiting on. No thread, so nothing is announced anywhere;
    /// the app shows the session directly and sends its own first prompt
    /// through the session once this create answers.
    OpenRequested {
        /// Remote repository supplied by Macro, if selected.
        repo_url: Option<String>,
        /// The id to create the session under.
        session: AgentSessionId,
        /// The agent the session runs for.
        bot: BotId,
        /// Who asked; owns the session.
        sender: MacroUserIdStr<'static>,
        /// What opened the session, copied onto its create request.
        origin: TriggerOrigin,
    },
    /// Forward a message into a session that already exists, serving it
    /// first if this daemon is not already. Just the prompt: the harness
    /// service announces the reply into its channel from the trigger event
    /// it observed.
    PromptExisting {
        /// Stable identity shared with the backend announcement.
        message_id: Uuid,
        /// The session to feed.
        session: AgentSessionId,
        /// Who sent the message.
        sender: MacroUserIdStr<'static>,
        /// The message's text.
        content: String,
        /// Why the agent was called, forwarded with the prompt.
        context: Option<TriggerContext>,
    },
}

/// Why an event yielded no work. Only for logging - none of these are
/// errors, and the stream is left open either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skipped {
    /// No valid user sender, bot attribution, or requested owner to act for.
    NotFromUser,
    /// An event shape this daemon does not recognise yet - the trigger's
    /// vocabulary is non-exhaustive on purpose.
    Unrecognized,
}

/// Translate one trigger event into this daemon's work, or a reason to skip.
pub fn trigger_to_work(event: AgentTriggerTopicEvent) -> Result<TriggerWork, Skipped> {
    match event {
        AgentTriggerTopicEvent::New(NewAgentSessionEvent::Requested(
            AgentSessionRequestedEvent {
                repo_url,
                bot_id,
                session_id,
                owner,
                origin,
                context: _,
                runtime_user: _,
            },
        )) => {
            let sender = MacroUserIdStr::try_from(owner).map_err(|_| Skipped::NotFromUser)?;
            Ok(TriggerWork::OpenRequested {
                repo_url,
                session: session_id,
                bot: bot_id,
                sender,
                origin,
            })
        }
        AgentTriggerTopicEvent::New(NewAgentSessionEvent::AssignedToTask(assigned)) => {
            Ok(TriggerWork::OpenAndPrompt {
                reuse_origin_message: true,
                bot: assigned.bot_id,
                sender: assigned.actor,
                // The task travels in the context; the prompt is only what to
                // do with it. Events from producers that predate the context
                // carry the whole brief instead.
                content: match &assigned.context {
                    Some(_) => assignment_instructions(&assigned.parent),
                    None => assigned.prompt,
                },
                parent: assigned.parent,
                thread_id: assigned.discussion_id,
                message_id: assigned.discussion_id,
                context: assigned.context,
                origin: Box::new(assigned.origin),
            })
        }
        AgentTriggerTopicEvent::New(event) => {
            let origin = event.origin();
            let Some(OpeningMention {
                bot_id,
                message,
                context,
            }) = event.mention()
            else {
                return Err(Skipped::Unrecognized);
            };
            let sender = message.invoking_user().ok_or(Skipped::NotFromUser)?;
            Ok(TriggerWork::OpenAndPrompt {
                reuse_origin_message: false,
                bot: bot_id,
                sender,
                parent: message.parent,
                // A top-level mention roots its own thread; a mention inside
                // a thread answers into that thread.
                thread_id: message.thread_id.unwrap_or(message.message_id),
                message_id: message.message_id,
                content: message.content,
                context,
                origin: Box::new(origin),
            })
        }
        AgentTriggerTopicEvent::Existing(event) => {
            let Some(SessionMessage {
                session_id,
                message,
                context,
                ..
            }) = event.session_message()
            else {
                return Err(Skipped::Unrecognized);
            };
            let sender = message.invoking_user().ok_or(Skipped::NotFromUser)?;
            Ok(TriggerWork::PromptExisting {
                message_id: message.message_id,
                session: session_id,
                sender,
                content: message.content,
                context,
            })
        }
    }
}

/// Every event this daemon's stream asks for, scoped to the bound bots.
///
/// A name this daemon does not yet handle is still worth subscribing to -
/// it arrives, is recognised as unsupported, and is skipped - which beats
/// silently never being sent it.
pub fn trigger_filters(bots: impl IntoIterator<Item = impl ToString>) -> Vec<WebhookFilter> {
    let ids: Vec<String> = bots.into_iter().map(|bot| bot.to_string()).collect();
    vec![WebhookFilter {
        events: AgentTriggerEventName::iter()
            .map(|event| event.to_string())
            .collect(),
        ids: Some(ids),
    }]
}

/// Executes translated work. The one capability the stream listener needs,
/// so tests can drive it without a live service or harness.
pub trait WorkExecutor: Send + Sync + 'static {
    /// Do one event's work. A delivered event is not redelivered, so the listener logs a
    /// failure and keeps the stream open.
    fn execute(
        &self,
        work: TriggerWork,
    ) -> impl Future<Output = Result<(), crate::dispatch::DispatchError>> + Send;
}

/// The envelope the stream delivers: the broker's, carrying a trigger event.
pub type TriggerEvent = Event<AgentTriggerTopicEvent>;

/// What became of one trigger event, recorded on its span as `outcome`, so
/// a failed event can be identified without including its error message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum EventOutcome {
    /// The work was done.
    Ok,
    /// The event asked for nothing this daemon does.
    Skipped,
    /// The repository or worktree could not be prepared.
    Workspace,
    /// The service could not be reached.
    ApiUnreachable,
    /// The service refused; `api_status` holds its status.
    ApiRefused,
    /// The thread's session already exists and could not be named.
    ApiConflict,
    /// The runtime gateway could not be dialed.
    Dial,
}

/// Record `outcome` on `span`, marking it failed unless the event was done
/// or skipped.
pub(crate) fn record_outcome(span: &tracing::Span, outcome: EventOutcome) {
    span.record("outcome", <&'static str>::from(outcome));
    if !matches!(outcome, EventOutcome::Ok | EventOutcome::Skipped) {
        span.record("otel.status_code", "ERROR");
    }
}

/// How long after its id was minted `event_id` reached this daemon: the time
/// it spent being published and delivered (or replayed) before any work on it
/// began. `None` for an id without a time, or one minted after `received`
/// (this machine's clock behind the service's).
pub(crate) fn receipt_lag(event_id: Uuid, received: SystemTime) -> Option<Duration> {
    let (seconds, nanos) = event_id.get_timestamp()?.to_unix();
    received
        .duration_since(UNIX_EPOCH + Duration::new(seconds, nanos))
        .ok()
}

/// Milliseconds for a span field: an `i64`, which OpenTelemetry exports as
/// a number (a `u64` arrives as a string).
pub(crate) fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

/// Translate one delivered event and execute it. Skippable events are
/// ignored; an execute failure is returned so the caller can log it.
///
/// The span holds what a slow event needs explained: how late it arrived
/// (`receipt_lag_ms`), what it asked for, and each phase's milliseconds,
/// which the executor records here and in its own child spans. Its closing
/// log line carries them all, for a daemon that exports no spans.
#[tracing::instrument(
    name = "macrod.trigger.handle",
    skip_all,
    fields(
        event_id = %event.event_id,
        receipt_lag_ms = tracing::field::Empty,
        work = tracing::field::Empty,
        session_id = tracing::field::Empty,
        resumed = tracing::field::Empty,
        workspace_prepare_ms = tracing::field::Empty,
        create_ms = tracing::field::Empty,
        ensure_connected_ms = tracing::field::Empty,
        prompt_ms = tracing::field::Empty,
        outcome = tracing::field::Empty,
        api_status = tracing::field::Empty,
        otel.status_code = tracing::field::Empty,
    )
)]
pub async fn handle_event<Executor: WorkExecutor>(
    event: TriggerEvent,
    executor: &Executor,
) -> Result<(), crate::dispatch::DispatchError> {
    let span = tracing::Span::current();
    if let Some(lag) = receipt_lag(event.event_id, SystemTime::now()) {
        span.record("receipt_lag_ms", millis(lag));
    }
    match trigger_to_work(event.event) {
        Ok(work) => {
            span.record("work", <&'static str>::from(&work));
            let started = Instant::now();
            let result = executor.execute(work).await;
            match &result {
                Ok(()) => record_outcome(&span, EventOutcome::Ok),
                Err(error) => {
                    record_outcome(&span, error.outcome());
                    let api_status = error.api_status();
                    if let Some(status) = api_status {
                        span.record("api_status", i64::from(status));
                    }
                    tracing::error!(
                        error_class = <&'static str>::from(error.outcome()),
                        api_status,
                        "agent-trigger dispatch failed"
                    );
                }
            }
            tracing::info!(
                elapsed_ms = millis(started.elapsed()),
                "agent-trigger event handled"
            );
            result
        }
        Err(skipped) => {
            record_outcome(&span, EventOutcome::Skipped);
            tracing::debug!(?skipped, "agent-trigger stream event skipped");
            Ok(())
        }
    }
}
