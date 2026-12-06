//! Composer requests for sessions on a bot's own runtime.
//!
//! Composition-root adapter: the request goes out on the agent-trigger topic
//! the same way a mention does, the runtime creates the session under the id
//! it was handed, and this side waits for that row to appear so the caller
//! gets the session back the way every other create does.

use std::time::Duration;

use agent_session::domain::error::AgentSessionError;
use agent_session::domain::model::{AgentSession, SessionSource};
use agent_session::domain::ports::{
    AgentSessionRepo, ExternalSessionRequester, RequestedExternalSession,
};
use agent_trigger::domain::broker_events::{AgentSessionMacroEvent, AgentSessionRequestedEvent};
use harnesses::outbound::pg_harness_repo::PgHarnessRepo;
use macro_event_broker::MacroEventBroker;
use model_owner::Owner;
use tracing::{Instrument as _, Span, field::Empty};

const POLL_INTERVAL: Duration = Duration::from_millis(250);

/// [`ExternalSessionRequester`] over the trigger topic and the session table.
pub struct BrokerExternalSessionRequests<Broker, Sessions> {
    broker: Broker,
    sessions: Sessions,
    harnesses: PgHarnessRepo,
}

impl<Broker, Sessions> BrokerExternalSessionRequests<Broker, Sessions> {
    /// Publish through `broker`; watch `sessions` for the created row;
    /// address the request to the bot's runtime through `harnesses`.
    pub fn new(broker: Broker, sessions: Sessions, harnesses: PgHarnessRepo) -> Self {
        Self {
            broker,
            sessions,
            harnesses,
        }
    }
}

/// How a request ended, recorded on its span.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
enum Outcome {
    /// The runtime created the session.
    Created,
    /// The id already held a session.
    Taken,
    /// The bot's harness was offline, so nothing was asked.
    Offline,
    /// The runtime did not create the session in time.
    TimedOut,
    /// A lookup or the publish failed.
    Failed,
}

/// A refused request and why, for its span.
struct Refusal {
    outcome: Outcome,
    error: AgentSessionError,
}

impl From<AgentSessionError> for Refusal {
    fn from(error: AgentSessionError) -> Self {
        Self {
            outcome: Outcome::Failed,
            error,
        }
    }
}

impl<Broker, Sessions> ExternalSessionRequester for BrokerExternalSessionRequests<Broker, Sessions>
where
    Broker: MacroEventBroker,
    Sessions: AgentSessionRepo,
{
    async fn request(
        &self,
        request: RequestedExternalSession,
    ) -> agent_session::domain::error::Result<AgentSession> {
        // The wait is otherwise dark: the runtime answers by writing a row,
        // not by calling back.
        let span = tracing::info_span!(
            "agent_session.external_request",
            session_id = %request.session_id,
            bot_id = %request.bot_id,
            answer_within_secs = request.answer_within.as_secs(),
            connected = Empty,
            outcome = Empty,
        );
        async {
            let result = self.ask(request).await;
            let outcome = match &result {
                Ok(_) => Outcome::Created,
                Err(refusal) => refusal.outcome,
            };
            Span::current().record("outcome", <&'static str>::from(outcome));
            result.map_err(|refusal| refusal.error)
        }
        .instrument(span)
        .await
    }
}

impl<Broker, Sessions> BrokerExternalSessionRequests<Broker, Sessions>
where
    Broker: MacroEventBroker,
    Sessions: AgentSessionRepo,
{
    async fn ask(&self, request: RequestedExternalSession) -> Result<AgentSession, Refusal> {
        let session_id = request.session_id;
        // A caller-named id that already holds a session is taken, whoever's
        // it is: answering with it would hand a retry or a racing create a
        // session this request did not open, and its first prompt with it.
        match self.sessions.get(session_id).await {
            Ok(_) => return Err(taken(session_id)),
            Err(AgentSessionError::NotFound(_)) => {}
            Err(error) => return Err(error.into()),
        }
        let runtime = self
            .harnesses
            .runtime_for_bot(request.bot_id)
            .await
            .map_err(|error| AgentSessionError::Unknown(anyhow::anyhow!(error)))?;
        // A bot bound to no harness may still be served by a webhook or an
        // SDK runtime, so only a harness's presence can refuse up front. One
        // that is offline cannot hear the request, and waiting for it holds
        // the caller for nothing.
        if let Some(runtime) = &runtime {
            Span::current().record("connected", runtime.connected);
            if !runtime.connected {
                return Err(Refusal {
                    outcome: Outcome::Offline,
                    error: AgentSessionError::RuntimeUnavailable(
                        "this agent's machine is offline; make sure macrod is running on it",
                    ),
                });
            }
        }
        // The runtime's stream authenticates as its harness's owner, not as
        // whichever teammate asked, so the request names both.
        let runtime_user = runtime.map(|runtime| runtime.user);
        let event = AgentSessionMacroEvent::requested_event(AgentSessionRequestedEvent {
            bot_id: request.bot_id,
            repo_url: request.repo_url,
            session_id,
            owner: request.owner.as_ref().to_owned(),
            origin: request.origin,
            // The requester's first prompt follows through the session's
            // control path once it exists; nothing composes it with this event.
            context: None,
            runtime_user,
        });
        self.broker
            .send_event(&event)
            .map_err(|error| AgentSessionError::Unknown(anyhow::anyhow!(error)))?
            .await
            .map_err(|error| AgentSessionError::Unknown(anyhow::anyhow!(error)))?
            .map_err(|error| AgentSessionError::Unknown(anyhow::anyhow!(error)))?;

        // The runtime creates the row; there is no other signal to wait on.
        let deadline = tokio::time::Instant::now() + request.answer_within;
        loop {
            match self.sessions.get(session_id).await {
                Ok(session) => {
                    // The id is the caller's, so the row may be a session
                    // someone else already holds. Never touch or return it.
                    if session.bot_id != request.bot_id
                        || session.owner_id != Owner::User(request.owner.clone())
                    {
                        return Err(taken(session_id));
                    }
                    if request.model.is_none() && request.source == SessionSource::User {
                        return Ok(session);
                    }
                    // The runtime created the row on the persona's default.
                    // The choice goes on the row now, ahead of the first
                    // prompt - which the caller cannot send before this
                    // answers - so the session binds on it, exactly as it
                    // would on the persona's own.
                    if let Some(model) = &request.model {
                        self.sessions.set_model(session_id, model).await?;
                    }
                    // The runtime does not know who started it either.
                    if request.source != SessionSource::User {
                        self.sessions
                            .set_origin(session_id, request.source, request.visibility)
                            .await?;
                    }
                    return Ok(self.sessions.get(session_id).await?);
                }
                Err(error) => {
                    if tokio::time::Instant::now() >= deadline {
                        // Warn: the caller has waited the whole timeout and
                        // gets an error, and nothing else records why.
                        tracing::warn!(
                            %session_id,
                            bot_id = %request.bot_id,
                            waited_secs = request.answer_within.as_secs(),
                            last_error = %error,
                            "no runtime created the requested session in time"
                        );
                        return Err(Refusal {
                            outcome: Outcome::TimedOut,
                            error: AgentSessionError::RuntimeUnavailable(
                                "this agent's machine did not open the session; make sure macrod is running and up to date",
                            ),
                        });
                    }
                }
            }
            tokio::time::sleep(POLL_INTERVAL).await;
        }
    }
}

fn taken(session_id: agent_session::domain::model::AgentSessionId) -> Refusal {
    Refusal {
        outcome: Outcome::Taken,
        error: AgentSessionError::SessionIdTaken(session_id),
    }
}

#[cfg(test)]
mod test;
