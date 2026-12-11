//! Redis command-bus listener composed around the harness domain service.

use std::sync::Arc;

use crate::model_providers::{MacrodModels, ModelProbeEvent};

use agent_harness_core::service::ForwardedCommands;
use agent_session_core::model::ReplicaId;
use futures::StreamExt as _;
use harness_id::HarnessId;
use redis::AsyncCommands as _;
use redis::{ExistenceCheck, SetExpiry, SetOptions};
use tracing::Instrument as _;
use {
    agent_harness_outbound::forward::COMMAND_CHANNEL,
    agent_harness_outbound::forward::RuntimeCommandRequest,
    agent_harness_outbound::forward::RuntimeCommandTarget,
};

#[cfg(test)]
mod test;

/// Ask whichever replica holds the guest daemon's socket of `computer_id`
/// to hand it the computer's agent teammate (`agent.deliver`). No
/// credential travels in this message: that replica issues the agent's
/// environment itself (each first-start issue retires the agent's previous
/// key, so it keeps what it issued for the socket and re-sends that).
#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct DeliverAgent {
    pub(crate) deliver_agent_computer: hosted_runtimes_core::ids::ComputerId,
    pub(crate) generation: hosted_runtimes_core::enrollment::EnrollmentGeneration,
    /// W3C context of the operator's hand-off, so the delivery joins its trace.
    pub(crate) trace_context: std::collections::HashMap<String, String>,
    /// Set for an operator's redelivery to a running agent: the holder
    /// issues afresh (keeping the agent's current key until it reports
    /// online with the new one) and answers on [`redelivery_answer_key`].
    /// Never on the wire as a hand-off: it travels as a [`RedeliverAgent`].
    #[serde(skip)]
    pub(crate) redelivery: Option<uuid::Uuid>,
}

/// An operator's redelivery on the bus. Its own event, with field names a
/// [`DeliverAgent`] lacks, so it is never carried out as a first-start
/// hand-off (whose issue revokes the agent's key at once).
#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct RedeliverAgent {
    pub(crate) redeliver_agent_computer: hosted_runtimes_core::ids::ComputerId,
    pub(crate) generation: hosted_runtimes_core::enrollment::EnrollmentGeneration,
    pub(crate) trace_context: std::collections::HashMap<String, String>,
    /// The redelivery's id, which its answer is filed under.
    pub(crate) redelivery: uuid::Uuid,
}

impl From<RedeliverAgent> for DeliverAgent {
    fn from(request: RedeliverAgent) -> Self {
        Self {
            deliver_agent_computer: request.redeliver_agent_computer,
            generation: request.generation,
            trace_context: request.trace_context,
            redelivery: Some(request.redelivery),
        }
    }
}

impl DeliverAgent {
    /// A first-start hand-off under the current span.
    pub(crate) fn new(
        computer_id: hosted_runtimes_core::ids::ComputerId,
        generation: hosted_runtimes_core::enrollment::EnrollmentGeneration,
    ) -> Self {
        Self {
            deliver_agent_computer: computer_id,
            generation,
            trace_context: agent_harness_outbound::forward::current_trace_context(),
            redelivery: None,
        }
    }

    fn span(&self) -> tracing::Span {
        let span = tracing::info_span!(
            "computer.agent.deliver",
            otel.kind = "consumer",
            messaging.system = "redis",
            computer_id = %self.deliver_agent_computer,
            generation = i64::from(self.generation.get()),
            redelivery = self.redelivery.is_some(),
            delivered = tracing::field::Empty,
        );
        agent_harness_outbound::forward::adopt_trace_context(&span, &self.trace_context);
        span
    }
}

/// The runtime bus could not carry a message.
#[derive(Debug, thiserror::Error)]
pub enum RuntimeBusError {
    #[error("could not encode a runtime bus message")]
    Encode(#[from] serde_json::Error),
    #[error("could not publish on the runtime bus")]
    Publish(#[from] redis::RedisError),
}

/// Broadcast a [`DeliverAgent`] to every replica.
pub(crate) async fn publish_deliver_agent(
    redis: &redis::Client,
    request: &DeliverAgent,
) -> Result<(), RuntimeBusError> {
    let payload = serde_json::to_string(request)?;
    redis
        .get_multiplexed_async_connection()
        .await?
        .publish::<_, _, ()>(COMMAND_CHANNEL, payload)
        .await?;
    Ok(())
}

/// How long an operator's redelivery waits for the replica holding the
/// guest's socket to answer: past the authentication service's issue
/// timeout and the guest's own answer.
const REDELIVERY_ANSWER_WAIT: std::time::Duration = std::time::Duration::from_secs(75);

/// How long an unread answer stays in Redis.
const REDELIVERY_ANSWER_KEPT_SECONDS: i64 = 300;

/// How long one computer's redelivery excludes another: past the wait, so
/// an unanswered one keeps it until its holder must be done.
const REDELIVERY_LOCK_SECONDS: u64 = 180;

/// The Redis list the holder of the guest's socket answers redelivery `id` on.
pub(crate) fn redelivery_answer_key(id: uuid::Uuid) -> String {
    format!("agent-harness.agent-redelivery.{id}")
}

/// Broadcast a redelivery and wait for the replica holding the guest's
/// socket to say whether the guest installed the environment: not when it
/// could not, or when no replica answered within [`REDELIVERY_ANSWER_WAIT`].
/// One computer's redeliveries run one at a time (a Redis lock), so two
/// sends can't land out of order and leave the agent on a retired key.
pub(crate) async fn request_redelivery(
    redis: &redis::Client,
    computer_id: hosted_runtimes_core::ids::ComputerId,
    generation: hosted_runtimes_core::enrollment::EnrollmentGeneration,
) -> Result<hosted_runtimes_core::agent_redelivery::RedeliveryHandOff, RuntimeBusError> {
    use hosted_runtimes_core::agent_redelivery::RedeliveryHandOff;

    let id = uuid::Uuid::now_v7();
    let lock = format!("agent-harness.agent-redelivery.lock.{computer_id}");
    // A blocking pop outlasts the default response timeout.
    let config = redis::AsyncConnectionConfig::new().set_response_timeout(Some(
        REDELIVERY_ANSWER_WAIT + std::time::Duration::from_secs(5),
    ));
    let mut connection = redis
        .get_multiplexed_async_connection_with_config(&config)
        .await?;
    let locked: Option<String> = connection
        .set_options(
            &lock,
            id.to_string(),
            SetOptions::default()
                .conditional_set(ExistenceCheck::NX)
                .with_expiration(SetExpiry::EX(REDELIVERY_LOCK_SECONDS)),
        )
        .await?;
    if locked.is_none() {
        return Ok(RedeliveryHandOff::UnderWay);
    }

    let request = RedeliverAgent {
        redeliver_agent_computer: computer_id,
        generation,
        trace_context: agent_harness_outbound::forward::current_trace_context(),
        redelivery: id,
    };
    redis
        .get_multiplexed_async_connection()
        .await?
        .publish::<_, _, ()>(COMMAND_CHANNEL, serde_json::to_string(&request)?)
        .await?;
    // The answer is a list entry, so one pushed before the pop starts waits.
    let answer: Option<(String, String)> = connection
        .blpop(
            redelivery_answer_key(id),
            REDELIVERY_ANSWER_WAIT.as_secs_f64(),
        )
        .await?;
    let Some((_, delivered)) = answer else {
        // Unanswered: the holder may still send, so the lock stays until it
        // expires.
        return Ok(RedeliveryHandOff::NotSent);
    };
    // Answered, so sent or not, it is over; free the computer unless the lock
    // already expired and another redelivery took it.
    let holder: Option<String> = connection.get(&lock).await?;
    if holder.as_deref() == Some(id.to_string().as_str()) {
        connection.del::<_, ()>(&lock).await?;
    }
    Ok(if delivered == "true" {
        RedeliveryHandOff::Sent
    } else {
        RedeliveryHandOff::NotSent
    })
}

/// Answer redelivery `id` for whoever waits on it.
pub(crate) async fn answer_redelivery(
    redis: &redis::Client,
    id: uuid::Uuid,
    delivered: bool,
) -> Result<(), RuntimeBusError> {
    let key = redelivery_answer_key(id);
    redis::pipe()
        .atomic()
        .lpush(&key, delivered.to_string())
        .ignore()
        .expire(&key, REDELIVERY_ANSWER_KEPT_SECONDS)
        .ignore()
        .query_async::<()>(&mut redis.get_multiplexed_async_connection().await?)
        .await?;
    Ok(())
}

/// Hands an issued agent to a computer's guest daemon (`agent.deliver`):
/// whether the guest installed it.
pub(crate) type SendAgent = Arc<
    dyn Fn(
            hosted_runtimes_core::ids::ComputerId,
            hosted_runtimes_core::agent::AgentEnrollment,
        ) -> futures::future::BoxFuture<'static, bool>
        + Send
        + Sync,
>;

/// The guest socket this replica holds for a computer, if any.
pub(crate) type GuestConnectionOf = Arc<
    dyn Fn(
            hosted_runtimes_core::ids::ComputerId,
        ) -> Option<hosted_runtimes_core::guest::GuestConnectionId>
        + Send
        + Sync,
>;

/// Carry out a [`DeliverAgent`] on this replica: only the one holding the
/// computer's guest socket issues the agent's environment, then hands it to
/// the guest. Whether the guest installed it; `None` when this replica
/// doesn't hold the socket.
pub(crate) async fn deliver_agent_to_guest(
    request: DeliverAgent,
    agents: Arc<dyn hosted_runtimes_core::agent::AgentEnrollmentSource>,
    issued: Arc<IssuedAgents>,
    connection_of: GuestConnectionOf,
    send: SendAgent,
) -> Option<bool> {
    let computer_id = request.deliver_agent_computer;
    let connection = connection_of(computer_id)?;
    let span = request.span();
    let delivered = async move {
        let enrollment = match request.redelivery {
            Some(_) => {
                issued
                    .reissue(computer_id, request.generation, connection, &*agents)
                    .await
            }
            None => {
                issued
                    .get_or_issue(computer_id, request.generation, connection, &*agents)
                    .await
            }
        };
        let Some(enrollment) = enrollment else {
            tracing::Span::current().record("delivered", false);
            return false;
        };
        let delivered = send(computer_id, enrollment).await;
        tracing::Span::current().record("delivered", delivered);
        delivered
    }
    .instrument(span)
    .await;
    Some(delivered)
}

/// How long this replica re-sends the environment it issued for a computer's
/// enrollment instead of issuing again: past the agent's start deadline.
const ISSUED_AGENT_KEPT_FOR: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// The agent environments this replica issued, so a repeated hand-off sends
/// the same credentials rather than rotating the key the starting agent
/// already holds. Kept only for [`ISSUED_AGENT_KEPT_FOR`]; values are wiped
/// when dropped.
#[derive(Default)]
pub(crate) struct IssuedAgents(tokio::sync::Mutex<std::collections::HashMap<Enrollment, Issued>>);

/// One creation of a computer's guest.
type Enrollment = (
    hosted_runtimes_core::ids::ComputerId,
    hosted_runtimes_core::enrollment::EnrollmentGeneration,
);

/// When and on which guest socket an environment was issued, and the
/// environment.
type Issued = (
    std::time::Instant,
    hosted_runtimes_core::guest::GuestConnectionId,
    hosted_runtimes_core::agent::AgentEnrollment,
);

impl IssuedAgents {
    /// The environment kept for the enrollment on this socket, issued first
    /// if none is. A redial issues again: another replica may have issued,
    /// and so revoked the kept key, while the guest was away. The lock spans
    /// `issue`, so hand-offs racing for one enrollment issue once.
    async fn get_or_issue(
        &self,
        computer_id: hosted_runtimes_core::ids::ComputerId,
        generation: hosted_runtimes_core::enrollment::EnrollmentGeneration,
        connection: hosted_runtimes_core::guest::GuestConnectionId,
        agents: &dyn hosted_runtimes_core::agent::AgentEnrollmentSource,
    ) -> Option<hosted_runtimes_core::agent::AgentEnrollment> {
        let mut issued = self.0.lock().await;
        issued.retain(|_, (at, _, _)| at.elapsed() < ISSUED_AGENT_KEPT_FOR);
        if let Some((_, kept_on, enrollment)) = issued.get(&(computer_id, generation))
            && *kept_on == connection
        {
            return Some(enrollment.clone());
        }
        let enrollment = issued_enrollment(agents.issue(computer_id, generation).await)?;
        issued.insert(
            (computer_id, generation),
            (std::time::Instant::now(), connection, enrollment.clone()),
        );
        Some(enrollment)
    }

    /// An operator's redelivery: always issue afresh for the running guest
    /// (`AgentEnrollmentSource::redeliver`, which keeps the agent's current
    /// key until it reports online with the new one), and keep the new
    /// environment in place of whatever was kept, so a later hand-off on
    /// this socket never sends superseded credentials.
    async fn reissue(
        &self,
        computer_id: hosted_runtimes_core::ids::ComputerId,
        generation: hosted_runtimes_core::enrollment::EnrollmentGeneration,
        connection: hosted_runtimes_core::guest::GuestConnectionId,
        agents: &dyn hosted_runtimes_core::agent::AgentEnrollmentSource,
    ) -> Option<hosted_runtimes_core::agent::AgentEnrollment> {
        let mut issued = self.0.lock().await;
        issued.retain(|_, (at, _, _)| at.elapsed() < ISSUED_AGENT_KEPT_FOR);
        let enrollment = issued_enrollment(agents.redeliver(computer_id, generation).await)?;
        issued.insert(
            (computer_id, generation),
            (std::time::Instant::now(), connection, enrollment.clone()),
        );
        Some(enrollment)
    }
}

/// The issued enrollment, or `None` (logged) when there is nothing to hand
/// over.
fn issued_enrollment(
    issued: Result<
        Option<hosted_runtimes_core::agent::AgentEnrollment>,
        hosted_runtimes_core::agent::AgentEnrollmentError,
    >,
) -> Option<hosted_runtimes_core::agent::AgentEnrollment> {
    match issued {
        Ok(Some(enrollment)) => Some(enrollment),
        Ok(None) => {
            tracing::warn!("the computer runs no agent; nothing to hand over");
            None
        }
        Err(error) => {
            tracing::warn!(?error, "could not issue the agent's environment");
            None
        }
    }
}

/// What this replica does with the computer events on the bus.
#[derive(Clone)]
pub(crate) struct ComputerBusHandlers {
    /// Carries out an agent hand-off or redelivery.
    pub(crate) deliver_agent:
        Arc<dyn Fn(DeliverAgent) -> futures::future::BoxFuture<'static, ()> + Send + Sync>,
    pub(crate) forward_guest_command: ForwardGuestCommandTo,
}

/// Sends a guest command from the bus down this replica's socket for it.
pub(crate) type ForwardGuestCommandTo = Arc<
    dyn Fn(crate::computers::guest::ForwardGuestCommand) -> futures::future::BoxFuture<'static, ()>
        + Send
        + Sync,
>;

// Untagged: an agent hand-off's, redelivery's or guest command's required
// fields appear in no other event, so they are tried first.
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum RuntimeBusEvent {
    DeliverAgent(DeliverAgent),
    RedeliverAgent(RedeliverAgent),
    GuestCommand(Box<crate::computers::guest::ForwardGuestCommand>),
    Models(ModelProbeEvent),
    Command(Box<RuntimeCommandRequest>),
}

pub(crate) async fn consume_runtime_commands<Harness>(
    redis: redis::Client,
    replica: ReplicaId,
    connected: Arc<dyn Fn(HarnessId) -> bool + Send + Sync>,
    harness_service: Arc<Harness>,
    ready: tokio::sync::watch::Sender<bool>,
    models: MacrodModels,
    computers: ComputerBusHandlers,
) -> anyhow::Result<()>
where
    Harness: ForwardedCommands,
{
    let mut subscriber = redis.get_async_pubsub().await?;
    subscriber.subscribe(COMMAND_CHANNEL).await?;
    ready.send_replace(true);
    let mut requests = subscriber.into_on_message();
    let mut probes = tokio::task::JoinSet::new();
    loop {
        let request = tokio::select! {
            request = requests.next() => match request {
                Some(request) => request,
                None => break,
            },
            result = probes.join_next(), if !probes.is_empty() => {
                if let Some(Err(error)) = result {
                    tracing::error!(error = ?error, "runtime model observer task failed");
                }
                continue;
            }
        };
        let payload: String = match request.get_payload() {
            Ok(payload) => payload,
            Err(error) => {
                tracing::warn!(error = ?error, "dropping malformed runtime command broadcast");
                continue;
            }
        };
        let event: RuntimeBusEvent = match serde_json::from_str(&payload) {
            Ok(request) => request,
            Err(error) => {
                tracing::warn!(error = ?error, "dropping malformed runtime command broadcast");
                continue;
            }
        };
        let request = match event {
            RuntimeBusEvent::DeliverAgent(request) => {
                // Only the replica holding the connection delivers; the rest
                // find nothing to hand it to.
                probes.spawn((computers.deliver_agent)(request));
                continue;
            }
            RuntimeBusEvent::RedeliverAgent(request) => {
                probes.spawn((computers.deliver_agent)(request.into()));
                continue;
            }
            RuntimeBusEvent::GuestCommand(request) => {
                // Only the replica named sends it.
                probes.spawn((computers.forward_guest_command)(*request));
                continue;
            }
            RuntimeBusEvent::Command(request) => *request,
            RuntimeBusEvent::Models(event) => {
                let models = models.clone();
                probes.spawn(async move {
                    models
                        .observe(event)
                        .await
                        .inspect_err(|error| {
                            tracing::error!(error = ?error, "runtime model bus event failed");
                        })
                        .ok();
                });
                continue;
            }
        };
        let redis = redis.clone();
        let harness_service = Arc::clone(&harness_service);
        let connected = Arc::clone(&connected);
        let span = request.processing_span();
        tokio::spawn(
            async move {
                let request_id = request.request_id();
                let session = request.session();
                let selected = match request.target() {
                    RuntimeCommandTarget::Replica(target) => target == replica.as_uuid(),
                    RuntimeCommandTarget::Harness(harness) if connected(harness) => {
                        let mut connection = match redis.get_multiplexed_async_connection().await {
                            Ok(connection) => connection,
                            Err(error) => {
                                tracing::error!(error = ?error, "failed to claim a harness command");
                                return;
                            }
                        };
                        connection
                            .set_options::<_, _, Option<String>>(
                                format!("agent-harness.runtime-command.claim.{request_id}"),
                                replica.as_uuid().to_string(),
                                SetOptions::default()
                                    .conditional_set(ExistenceCheck::NX)
                                    .with_expiration(SetExpiry::EX(120)),
                            )
                            .await
                            .is_ok_and(|result| result.is_some())
                    }
                    RuntimeCommandTarget::Harness(_) => false,
                };
                if selected {
                    // Legacy Redis rolling-deploy fallback (old -> new replicas).
                    // Remove this arm and the `address == None` sender fallback in
                    // a follow-up cleanup PR once one dev + prod rolling deploy completes.
                    tracing::warn!(
                        %session,
                        request_id = %request_id,
                        "received legacy redis forwarded command during rolling deploy"
                    );
                    match harness_service
                        .execute_forwarded(session, request.into_command())
                        .await
                    {
                        Ok(outcome) => {
                            tracing::info!(%session, ?outcome, "executed a forwarded command");
                        }
                        Err(error) => {
                            tracing::error!(error = ?error, %session, "forwarded command failed");
                        }
                    }
                }
            }
            .instrument(span),
        );
    }
    anyhow::bail!("runtime command Redis subscription ended")
}
