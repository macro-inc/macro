//! Redis command-bus listener composed around the harness domain service.

use std::sync::Arc;

use crate::model_providers::{MacrodModels, ModelProbeEvent};

use agent_harness::domain::service::ForwardedCommands;
use agent_harness::outbound::forward::{
    COMMAND_CHANNEL, RuntimeCommandRequest, RuntimeCommandTarget,
};
use agent_session::domain::model::ReplicaId;
use futures::StreamExt as _;
use harness_id::HarnessId;
use redis::AsyncCommands as _;
use redis::{ExistenceCheck, SetExpiry, SetOptions};
use tracing::Instrument as _;

#[cfg(test)]
mod test;

/// Ask whichever replica holds the harness's runtime connection to hand it
/// the agent teammate of `computer_id`. No credential travels on the bus:
/// that replica issues the agent's environment itself (each first-start
/// issue retires the agent's previous key, so no other replica may) and
/// sends it down macrod's authenticated socket.
#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct DeliverAgent {
    pub(crate) deliver_agent_harness: HarnessId,
    pub(crate) computer_id: hosted_runtimes::domain::ids::ComputerId,
    pub(crate) generation: hosted_runtimes::domain::enrollment::EnrollmentGeneration,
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
/// [`DeliverAgent`] lacks, so a replica from before redeliveries drops it as
/// malformed instead of carrying it out as a first-start hand-off (whose
/// issue revokes the agent's key at once).
#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct RedeliverAgent {
    pub(crate) redeliver_agent_harness: HarnessId,
    pub(crate) computer_id: hosted_runtimes::domain::ids::ComputerId,
    pub(crate) generation: hosted_runtimes::domain::enrollment::EnrollmentGeneration,
    pub(crate) trace_context: std::collections::HashMap<String, String>,
    /// The redelivery's id, which its answer is filed under.
    pub(crate) redelivery: uuid::Uuid,
}

impl From<RedeliverAgent> for DeliverAgent {
    fn from(request: RedeliverAgent) -> Self {
        Self {
            deliver_agent_harness: request.redeliver_agent_harness,
            computer_id: request.computer_id,
            generation: request.generation,
            trace_context: request.trace_context,
            redelivery: Some(request.redelivery),
        }
    }
}

impl DeliverAgent {
    /// A first-start hand-off under the current span.
    pub(crate) fn new(
        harness: HarnessId,
        computer_id: hosted_runtimes::domain::ids::ComputerId,
        generation: hosted_runtimes::domain::enrollment::EnrollmentGeneration,
    ) -> Self {
        Self {
            deliver_agent_harness: harness,
            computer_id,
            generation,
            trace_context: agent_harness::outbound::forward::current_trace_context(),
            redelivery: None,
        }
    }

    fn span(&self) -> tracing::Span {
        let span = tracing::info_span!(
            "computer.agent.deliver",
            otel.kind = "consumer",
            messaging.system = "redis",
            computer_id = %self.computer_id,
            harness_id = %self.deliver_agent_harness,
            generation = i64::from(self.generation.get()),
            redelivery = self.redelivery.is_some(),
            delivered = tracing::field::Empty,
        );
        agent_harness::outbound::forward::adopt_trace_context(&span, &self.trace_context);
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

/// How long an operator's redelivery waits for the replica holding macrod's
/// socket to answer: past the authentication service's issue timeout.
const REDELIVERY_ANSWER_WAIT: std::time::Duration = std::time::Duration::from_secs(75);

/// How long an unread answer stays in Redis.
const REDELIVERY_ANSWER_KEPT_SECONDS: i64 = 300;

/// How long one computer's redelivery excludes another: past the wait, so
/// an unanswered one keeps it until its holder must be done.
const REDELIVERY_LOCK_SECONDS: u64 = 180;

/// The Redis list the holder of macrod's socket answers redelivery `id` on.
pub(crate) fn redelivery_answer_key(id: uuid::Uuid) -> String {
    format!("agent-harness.agent-redelivery.{id}")
}

/// Broadcast a redelivery and wait for the replica holding macrod's socket
/// to say whether it sent the environment: not sent when it could not, or
/// when no replica answered within [`REDELIVERY_ANSWER_WAIT`]. One
/// computer's redeliveries run one at a time (a Redis lock), so two sends
/// can't land out of order and leave the agent on a retired key.
pub(crate) async fn request_redelivery(
    redis: &redis::Client,
    harness: HarnessId,
    computer_id: hosted_runtimes::domain::ids::ComputerId,
    generation: hosted_runtimes::domain::enrollment::EnrollmentGeneration,
) -> Result<hosted_runtimes::domain::agent_redelivery::RedeliveryHandOff, RuntimeBusError> {
    use hosted_runtimes::domain::agent_redelivery::RedeliveryHandOff;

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
        redeliver_agent_harness: harness,
        computer_id,
        generation,
        trace_context: agent_harness::outbound::forward::current_trace_context(),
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

/// Sends an agent environment, with the setup trace the agent's start
/// joins, down a harness's runtime connection; whether this replica held it.
pub(crate) type SendAgent = Arc<
    dyn Fn(
            HarnessId,
            agent_runtime_protocol::domain::schema::v0::AgentEnvironment,
            Option<String>,
        ) -> futures::future::BoxFuture<'static, bool>
        + Send
        + Sync,
>;

/// Carry out a [`DeliverAgent`] on this replica: only the one holding the
/// harness's connection issues the agent's environment, then sends it down
/// macrod's socket. Whether it sent it; `None` when this replica doesn't
/// hold the connection.
pub(crate) async fn deliver_agent_to_runtime(
    request: DeliverAgent,
    agents: Arc<dyn hosted_runtimes::domain::agent::AgentEnrollmentSource>,
    issued: Arc<IssuedAgents>,
    connection_of: Arc<
        dyn Fn(HarnessId) -> Option<agent_harness::domain::ports::RuntimeConnectionId>
            + Send
            + Sync,
    >,
    send: SendAgent,
) -> Option<bool> {
    let connection = connection_of(request.deliver_agent_harness)?;
    let span = request.span();
    let delivered = async move {
        let environment = match request.redelivery {
            Some(_) => {
                issued
                    .reissue(
                        request.computer_id,
                        request.generation,
                        connection,
                        &*agents,
                    )
                    .await
            }
            None => {
                issued
                    .get_or_issue(
                        request.computer_id,
                        request.generation,
                        connection,
                        &*agents,
                    )
                    .await
            }
        };
        let Some(environment) = environment else {
            tracing::Span::current().record("delivered", false);
            return false;
        };
        let delivered = send(
            request.deliver_agent_harness,
            environment,
            hosted_runtimes::domain::telemetry::traceparent(),
        )
        .await;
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
    hosted_runtimes::domain::ids::ComputerId,
    hosted_runtimes::domain::enrollment::EnrollmentGeneration,
);

/// When and on which dial an environment was issued, and the environment.
type Issued = (
    std::time::Instant,
    agent_harness::domain::ports::RuntimeConnectionId,
    agent_runtime_protocol::domain::schema::v0::AgentEnvironment,
);

impl IssuedAgents {
    /// The environment kept for the enrollment on this dial, issued first if
    /// none is. A redial issues again: another replica may have issued, and
    /// so revoked the kept key, while macrod was away. The lock spans
    /// `issue`, so hand-offs racing for one enrollment issue once.
    async fn get_or_issue(
        &self,
        computer_id: hosted_runtimes::domain::ids::ComputerId,
        generation: hosted_runtimes::domain::enrollment::EnrollmentGeneration,
        connection: agent_harness::domain::ports::RuntimeConnectionId,
        agents: &dyn hosted_runtimes::domain::agent::AgentEnrollmentSource,
    ) -> Option<agent_runtime_protocol::domain::schema::v0::AgentEnvironment> {
        let mut issued = self.0.lock().await;
        issued.retain(|_, (at, _, _)| at.elapsed() < ISSUED_AGENT_KEPT_FOR);
        if let Some((_, kept_on, environment)) = issued.get(&(computer_id, generation))
            && *kept_on == connection
        {
            return Some(environment.clone());
        }
        let environment = agent_environment(agents.issue(computer_id, generation).await)?;
        issued.insert(
            (computer_id, generation),
            (std::time::Instant::now(), connection, environment.clone()),
        );
        Some(environment)
    }

    /// An operator's redelivery: always issue afresh for the running guest
    /// (`AgentEnrollmentSource::redeliver`, which keeps the agent's current
    /// key until it reports online with the new one), and keep the new
    /// environment in place of whatever was kept, so a later hand-off on
    /// this dial never sends superseded credentials.
    async fn reissue(
        &self,
        computer_id: hosted_runtimes::domain::ids::ComputerId,
        generation: hosted_runtimes::domain::enrollment::EnrollmentGeneration,
        connection: agent_harness::domain::ports::RuntimeConnectionId,
        agents: &dyn hosted_runtimes::domain::agent::AgentEnrollmentSource,
    ) -> Option<agent_runtime_protocol::domain::schema::v0::AgentEnvironment> {
        let mut issued = self.0.lock().await;
        issued.retain(|_, (at, _, _)| at.elapsed() < ISSUED_AGENT_KEPT_FOR);
        let environment = agent_environment(agents.redeliver(computer_id, generation).await)?;
        issued.insert(
            (computer_id, generation),
            (std::time::Instant::now(), connection, environment.clone()),
        );
        Some(environment)
    }
}

/// The environment macrod gets for an issued enrollment, or `None` (logged)
/// when there is nothing to hand over.
fn agent_environment(
    issued: Result<
        Option<hosted_runtimes::domain::agent::AgentEnrollment>,
        hosted_runtimes::domain::agent::AgentEnrollmentError,
    >,
) -> Option<agent_runtime_protocol::domain::schema::v0::AgentEnvironment> {
    let enrollment = match issued {
        Ok(Some(enrollment)) => enrollment,
        Ok(None) => {
            tracing::warn!("the computer runs no agent; nothing to hand over");
            return None;
        }
        Err(error) => {
            tracing::warn!(?error, "could not issue the agent's environment");
            return None;
        }
    };
    let mut environment = agent_runtime_protocol::domain::schema::v0::AgentEnvironment(
        enrollment
            .env
            .expose()
            .iter()
            .map(|(key, value)| (key.as_str().to_owned(), value.clone()))
            .collect(),
    );
    // The computer's browser network key joins the environment here;
    // the registry sends it only to a runtime whose image keeps it from
    // the agent (`RuntimeRegistry::apply_agent`).
    if let Some(key) = &enrollment.browser_network_key {
        environment.0.insert(
            agent_runtime_protocol::domain::schema::v0::BROWSER_NETWORK_KEY_VARIABLE.to_owned(),
            key.expose().to_owned(),
        );
    }
    Some(environment)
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
                    // The forwarding replica answered its caller the moment it
                    // published, so this is the only record that the command
                    // arrived anywhere and what became of it. Logged on
                    // success too: a session whose queue never drains is
                    // debugged by asking whether its commands reached the
                    // replica that manages it.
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
