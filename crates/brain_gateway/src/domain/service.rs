//! One brain call: check the agent, hold the request to policy, forward it,
//! and meter the answer.

use std::sync::Arc;

use ai_usage::UsageRecorder;
use ai_usage::financial::RunId;
use bytes::Bytes;
use tracing::{Instrument, Span};

use super::metering::UsageMeter;
use super::models::BrainModel;
use super::ports::{BrainCallers, CallerRefusal, ProviderCall, ProviderWire};
use super::rejection::Rejection;
use super::request::{self, Target};
use super::stream::{self, CallerBody};

/// A brain request as it came in.
pub struct BrainRequest {
    /// The route and what its path and query said.
    pub target: Target,
    /// The bearer key, if one was sent.
    pub key: Option<String>,
    /// The brain's own id for the wake or turn (`x-macro-invocation`), which
    /// the usage journal keeps as the call's run.
    pub invocation: Option<uuid::Uuid>,
    /// The JSON body.
    pub body: Bytes,
}

/// The provider's answer, passed on.
pub struct BrainAnswer {
    /// The provider's status.
    pub status: u16,
    /// Its `content-type`.
    pub content_type: Option<String>,
    /// Its request id header, passed on as `x-request-id`.
    pub request_id: Option<String>,
    /// Its `retry-after`.
    pub retry_after: Option<String>,
    /// The body.
    pub body: CallerBody,
}

/// The gateway for one provider.
pub struct BrainGateway<Wire, Callers> {
    wire: Arc<Wire>,
    callers: Callers,
    recorder: Arc<dyn UsageRecorder>,
    /// Where stream pumps and journal writes run; shutdown waits for it.
    tasks: tokio_util::task::TaskTracker,
}

impl<Wire, Callers> BrainGateway<Wire, Callers>
where
    Wire: ProviderWire,
    Callers: BrainCallers,
{
    /// A gateway forwarding to `wire`.
    pub fn new(
        wire: Wire,
        callers: Callers,
        recorder: Arc<dyn UsageRecorder>,
        tasks: tokio_util::task::TaskTracker,
    ) -> Self {
        Self {
            wire: Arc::new(wire),
            callers,
            recorder,
            tasks,
        }
    }

    /// The provider this gateway forwards to.
    pub fn wire(&self) -> &Wire {
        &self.wire
    }

    /// Serve one call. `span` is the call's span, kept open until its answer
    /// is done; the fields it records are the inbound adapter's.
    pub async fn call(&self, request: BrainRequest, span: &Span) -> Result<BrainAnswer, Rejection> {
        let BrainRequest {
            target,
            key,
            invocation,
            body,
        } = request;
        let key = key.ok_or(Rejection::from(CallerRefusal::Unauthenticated))?;
        let caller = self.callers.authorize(&key).await?;
        span.record("agent.user.id", caller.telemetry_id.as_str());
        span.record("agent.team.id", tracing::field::display(caller.team_id));

        let checked = request::check(&target, &body, |model: BrainModel| self.wire.serves(model))?;
        span.record("gen_ai.request.model", checked.model.wire_id());
        span.record("brain.stream", checked.streaming);

        let body = match serde_json::to_vec(&checked.body) {
            Ok(body) => Bytes::from(body),
            Err(_) => return Err(Rejection::invalid("request body must be a JSON object")),
        };

        let run = invocation
            .and_then(|id| RunId::try_from(id).ok())
            .unwrap_or_default();
        let meter = UsageMeter::begin(
            self.recorder.clone(),
            &caller,
            checked.model,
            run,
            self.tasks.clone(),
            span.clone(),
        )
        .await;

        let call = ProviderCall {
            model: checked.model,
            operation: checked.operation,
            body,
        };
        // The provider's answer is read on a task of `tasks`, so a caller
        // that hangs up before it came still has its usage metered.
        let (answered, reply) = tokio::sync::oneshot::channel();
        let wire = self.wire.clone();
        let tasks = self.tasks.clone();
        let answer_span = span.clone();
        self.tasks.spawn(
            async move {
                let mut answered = answered;
                let work = answer(wire, call, meter, tasks, answer_span.clone());
                tokio::pin!(work);
                let answer = tokio::select! {
                    answer = &mut work => answer,
                    () = answered.closed() => {
                        answer_span.record("brain.caller", "hung_up");
                        if tokio::time::timeout(stream::DRAIN_TIMEOUT, work).await.is_err() {
                            tracing::warn!(
                                "a brain answer outlived its drain after the caller hung up"
                            );
                        }
                        return;
                    }
                };
                // A caller gone by now drops the answer; a stream's pump
                // then drains it.
                let _ = answered.send(answer);
            }
            .instrument(span.clone()),
        );
        reply.await.unwrap_or(Err(Rejection::UPSTREAM_UNREACHABLE))
    }
}

/// Forward `call` and pass its answer on, metered by `meter`.
async fn answer<Wire: ProviderWire>(
    wire: Arc<Wire>,
    call: ProviderCall,
    mut meter: UsageMeter,
    tasks: tokio_util::task::TaskTracker,
    span: Span,
) -> Result<BrainAnswer, Rejection> {
    let private = call.model.keeps_thoughts_private();
    let answer = match wire.forward(call).await {
        Ok(answer) => answer,
        Err(error) => {
            tracing::warn!(error = ?error, "a brain call could not reach its provider");
            meter.usage().broke();
            return Err(Rejection::UPSTREAM_UNREACHABLE);
        }
    };
    meter.answered(answer.request_id.as_deref());

    let success = (200..300).contains(&answer.status);
    if !success && private {
        // Read for the journal, then dropped: its words stay here.
        let _ = stream::buffered(answer.body, meter).await;
        let retry_after = answer
            .retry_after
            .as_deref()
            .and_then(|seconds| seconds.trim().parse().ok())
            .map(std::time::Duration::from_secs);
        return Err(Rejection::provider_refused(answer.status, retry_after));
    }
    let event_stream = answer
        .content_type
        .as_deref()
        .is_some_and(|value| value.starts_with("text/event-stream"));
    // Recorded once the answer can be passed on: a whole answer that
    // breaks is the inbound adapter's 503 instead.
    let body = if event_stream {
        record_answer(&span, answer.status);
        stream::streamed(answer.body, meter, &tasks, span, success)
    } else {
        let body = stream::buffered(answer.body, meter).await?;
        record_answer(&span, answer.status);
        body
    };
    Ok(BrainAnswer {
        status: answer.status,
        content_type: answer.content_type,
        request_id: answer.request_id,
        retry_after: answer.retry_after,
        body,
    })
}

/// The provider's status and what it means for the call, on its span.
fn record_answer(span: &Span, status: u16) {
    span.record("http.response.status_code", i64::from(status));
    if (200..300).contains(&status) {
        span.record("brain.outcome", "forwarded");
    } else {
        span.record("brain.outcome", "upstream_error");
        if status >= 500 {
            span.record("otel.status_code", "ERROR");
        }
    }
}
