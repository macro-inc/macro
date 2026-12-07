//! Redis implementation of [`CommandForwarder`].

use agent_session_core::model::{AgentSessionId, ReplicaId};
use harness_id::HarnessId;
use redis::AsyncCommands as _;
use redis::{ExistenceCheck, SetExpiry, SetOptions};
use std::collections::HashMap;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;

use agent_harness_core::error::{HarnessError, Result};
use agent_harness_core::model::HarnessCommand;
use agent_harness_core::ports::{CommandForwarder, CommandTarget, Forwarded};

/// Broadcasts commands to the responsible harness replica over Redis.
#[derive(Clone)]
pub struct RedisCommandForwarder {
    redis: redis::Client,
}

impl RedisCommandForwarder {
    /// Build a Redis command forwarder.
    pub fn new(redis: redis::Client) -> Self {
        Self { redis }
    }
}

impl CommandForwarder for RedisCommandForwarder {
    #[tracing::instrument(
        name = "agent.command.forward",
        err,
        skip(self, command),
        fields(
            agent.session.id = %session,
            messaging.message.id = tracing::field::Empty,
            agent.command.claimed = tracing::field::Empty,
        )
    )]
    async fn forward(
        &self,
        session: AgentSessionId,
        command: HarnessCommand,
        target: CommandTarget,
    ) -> Result<Forwarded> {
        let request_id = macro_uuid::Uuid::new_v4();
        tracing::Span::current()
            .record("messaging.message.id", tracing::field::display(request_id));
        let request = RuntimeCommandRequest {
            request_id,
            target: RuntimeCommandTarget::from(target),
            session,
            command,
            trace_context: current_trace_context(),
        };
        let payload = serde_json::to_string(&request)
            .map_err(|error| forward_error("serialize command request", error))?;
        // The claim wait blocks past the default response timeout.
        let config = redis::AsyncConnectionConfig::new()
            .set_response_timeout(Some(CLAIM_WAIT + CLAIM_WAIT_MARGIN));
        let mut publisher = self
            .redis
            .get_multiplexed_async_connection_with_config(&config)
            .await
            .map_err(|error| forward_error("open command publisher", error))?;
        publisher
            .publish::<_, _, ()>(COMMAND_CHANNEL, payload)
            .await
            .map_err(|error| forward_error("publish command request", error))?;
        // The replica named runs it unconditionally while its lease is live.
        if matches!(target, CommandTarget::Replica(_)) {
            return Ok(Forwarded::Accepted);
        }
        let claimed = await_claim(&mut publisher, request_id)
            .await
            .map_err(|error| forward_error("await command claim", error))?;
        tracing::Span::current().record("agent.command.claimed", claimed);
        Ok(if claimed {
            Forwarded::Accepted
        } else {
            Forwarded::Unclaimed
        })
    }
}

/// How long a harness command's sender waits for a replica holding the
/// harness to claim it. The claim is a Redis write right after the
/// broadcast arrives, so this is all margin.
const CLAIM_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// Response-timeout headroom over [`CLAIM_WAIT`] for the blocking pop.
const CLAIM_WAIT_MARGIN: std::time::Duration = std::time::Duration::from_secs(5);

/// How long a claim, and an unread acknowledgement of one, stay in Redis.
const CLAIM_KEPT_SECONDS: u64 = 120;

/// The key the replica that runs harness command `request_id` sets, once.
fn claim_key(request_id: macro_uuid::Uuid) -> String {
    format!("agent-harness.runtime-command.claim.{request_id}")
}

/// The list a claim of harness command `request_id` is acknowledged on.
fn claimed_key(request_id: macro_uuid::Uuid) -> String {
    format!("agent-harness.runtime-command.claimed.{request_id}")
}

/// Whether a replica claimed harness command `request_id`.
///
/// Waits [`CLAIM_WAIT`] for a claim's acknowledgement, then takes the claim
/// for the sender: when that succeeds no replica ran or ever will run the
/// command, since a late claim finds it taken. When it fails, a replica
/// claimed it (its acknowledgement was late, or it predates them).
async fn await_claim(
    connection: &mut redis::aio::MultiplexedConnection,
    request_id: macro_uuid::Uuid,
) -> redis::RedisResult<bool> {
    let acknowledged: Option<(String, String)> = connection
        .blpop(claimed_key(request_id), CLAIM_WAIT.as_secs_f64())
        .await?;
    if acknowledged.is_some() {
        return Ok(true);
    }
    let taken_by_sender: Option<String> = connection
        .set_options(claim_key(request_id), UNCLAIMED, claim_options())
        .await?;
    Ok(taken_by_sender.is_none())
}

/// What the sender writes to a claim no replica took.
const UNCLAIMED: &str = "unclaimed";

fn claim_options() -> SetOptions {
    SetOptions::default()
        .conditional_set(ExistenceCheck::NX)
        .with_expiration(SetExpiry::EX(CLAIM_KEPT_SECONDS))
}

/// Redis channel broadcasting runtime commands to every harness replica.
pub const COMMAND_CHANNEL: &str = "agent-harness.runtime-commands";

/// A command broadcast received from another replica.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct RuntimeCommandRequest {
    request_id: macro_uuid::Uuid,
    target: RuntimeCommandTarget,
    session: AgentSessionId,
    command: HarnessCommand,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    trace_context: HashMap<String, String>,
}

/// The process-local destination selected by the command sender.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeCommandTarget {
    /// A specific session-owning replica.
    Replica(macro_uuid::Uuid),
    /// Whichever replica currently holds this harness runtime connection.
    Harness(HarnessId),
}

impl RuntimeCommandRequest {
    /// The unique ID used to claim and trace this command.
    #[must_use]
    pub fn request_id(&self) -> macro_uuid::Uuid {
        self.request_id
    }

    /// The replica or harness connection selected for execution.
    #[must_use]
    pub fn target(&self) -> RuntimeCommandTarget {
        self.target
    }

    /// The session receiving the command.
    #[must_use]
    pub fn session(&self) -> AgentSessionId {
        self.session
    }

    /// Consume the transport envelope and return its domain command.
    #[must_use]
    pub fn into_command(self) -> HarnessCommand {
        self.command
    }

    /// Claim this harness command for `replica`, which holds the harness:
    /// whether it is this replica's to run. Exactly one claim succeeds,
    /// the sender's own included (see [`CommandForwarder::forward`]), and a
    /// successful one is acknowledged to the waiting sender.
    pub async fn claim(
        &self,
        redis: &redis::Client,
        replica: ReplicaId,
    ) -> redis::RedisResult<bool> {
        let mut connection = redis.get_multiplexed_async_connection().await?;
        let claimed: Option<String> = connection
            .set_options(
                claim_key(self.request_id),
                replica.as_uuid().to_string(),
                claim_options(),
            )
            .await?;
        if claimed.is_none() {
            return Ok(false);
        }
        // Unacknowledged, the sender still finds the claim taken once it
        // stops waiting, so a failure here only costs it the wait.
        let key = claimed_key(self.request_id);
        let _ = redis::pipe()
            .atomic()
            .lpush(&key, replica.as_uuid().to_string())
            .ignore()
            .expire(&key, CLAIM_KEPT_SECONDS.cast_signed())
            .ignore()
            .query_async::<()>(&mut connection)
            .await
            .inspect_err(|error| {
                tracing::warn!(error = ?error, "could not acknowledge a harness command claim");
            });
        Ok(true)
    }

    /// Create a consumer span parented to the sender's propagated context.
    #[must_use]
    pub fn processing_span(&self) -> tracing::Span {
        runtime_command_span(self)
    }
}

impl From<CommandTarget> for RuntimeCommandTarget {
    fn from(target: CommandTarget) -> Self {
        match target {
            CommandTarget::Replica(replica) => Self::Replica(replica.as_uuid()),
            CommandTarget::Harness(harness) => Self::Harness(harness),
        }
    }
}

/// The current span's W3C trace context, to carry on a runtime bus message.
#[must_use]
pub fn current_trace_context() -> HashMap<String, String> {
    let context = tracing::Span::current().context();
    let mut carrier = HashMap::new();
    opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.inject_context(&context, &mut carrier);
    });
    carrier
}

fn runtime_command_span(request: &RuntimeCommandRequest) -> tracing::Span {
    let span = tracing::info_span!(
        "redis.process",
        otel.kind = "consumer",
        messaging.system = "redis",
        messaging.operation.name = "process",
        messaging.operation.type = "process",
        messaging.message.id = %request.request_id,
        agent.session.id = %request.session,
    );
    adopt_trace_context(&span, &request.trace_context);
    span
}

/// Parent `span` on the sender's context a runtime bus message carried.
pub fn adopt_trace_context(span: &tracing::Span, trace_context: &HashMap<String, String>) {
    let parent = opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.extract(trace_context)
    });
    let _ = span.set_parent(parent);
}

fn forward_error(operation: &'static str, error: impl std::fmt::Display) -> HarnessError {
    HarnessError::Forward(rootcause::report!("{operation}: {error}").into_dynamic())
}
