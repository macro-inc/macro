//! A call's usage, read from the provider's answer with `crates/ai/primitives/agent_loop`'s
//! parser and recorded when the answer is done: billed to the agent's
//! creator, kept per agent.
//!
//! Two records per call, as the Fireworks gateway does: the legacy
//! [`UsageRecorder`] event bills the tokens at the call's `ai_pricing` row,
//! and the tracking journal observes the call (begin and finalize, under
//! the brain's invocation as its run) and never bills. The journal
//! attributes a call to the agent that made it, never to a payer. A call whose usage
//! never came, or could not be trusted, leaves its journal row with the
//! reason, never nothing.

use std::sync::Arc;

use agent_loop::{ModelSpeed, PassthroughUsage, price_call};
use ai_usage_core::financial::{
    FinalizeInvocation, InvocationId, ProviderModel, RunId, UnresolvedReason, UsageEvidence,
};
use ai_usage_core::{
    AiFeature, CallDiagnostics, TrackedInvocation, UsageContext, UsageRecorder, UsageTracking,
};
use chrono::Utc;
use tracing::Span;

use super::models::{BrainCaller, BrainModel};
use super::ports::WakeStamps;

/// Delivery tries for one journal observation.
const TRACKING_TRIES: u8 = 3;

/// Meters one call from the moment it is sent. Dropping it records what
/// the answer said: once a stream ended or was drained, once a body was
/// read, or at once when the call failed.
pub(crate) struct UsageMeter {
    usage: PassthroughUsage,
    recorder: Arc<dyn UsageRecorder>,
    context: UsageContext,
    model: BrainModel,
    tracked: Option<(Arc<dyn UsageTracking>, TrackedInvocation)>,
    tasks: tokio_util::task::TaskTracker,
    /// The call's wake, stamped again when the answer ends.
    end: Option<EndStamp>,
    /// Kept open until the answer is done.
    span: Span,
}

/// The stamp a call's wake gets when its answer ends.
pub(crate) struct EndStamp {
    pub(crate) wakes: Arc<dyn WakeStamps>,
    pub(crate) wake: agent_wake::WakeId,
    pub(crate) caller: BrainCaller,
}

impl UsageMeter {
    /// Start metering `model` for `caller`, journaling under `run` (the
    /// brain's invocation, or a fresh run), and stamping `end` when done.
    pub(crate) async fn begin(
        recorder: Arc<dyn UsageRecorder>,
        caller: &BrainCaller,
        model: BrainModel,
        run: RunId,
        end: Option<EndStamp>,
        tasks: tokio_util::task::TaskTracker,
        span: Span,
    ) -> Self {
        let tracked = track_begin(&recorder, caller, model, run).await;
        Self {
            usage: PassthroughUsage::new(model.provider().protocol(), None),
            recorder,
            context: UsageContext::new(AiFeature::AgentSession, caller.payer.clone())
                .with_agent_user(caller.agent.clone()),
            model,
            tracked,
            tasks,
            end,
            span,
        }
    }

    /// The answer arrived: read it with its request id.
    pub(crate) fn answered(&mut self, request_id: Option<&str>) {
        self.usage = PassthroughUsage::new(self.model.provider().protocol(), request_id);
    }

    /// The parser the answer goes through.
    pub(crate) fn usage(&mut self) -> &mut PassthroughUsage {
        &mut self.usage
    }

    /// Whether the provider finished the answer.
    pub(crate) fn finished(&self) -> bool {
        self.usage.finished()
    }
}

impl Drop for UsageMeter {
    fn drop(&mut self) {
        if let Some(EndStamp {
            wakes,
            wake,
            caller,
        }) = self.end.take()
        {
            self.tasks.spawn(tracing::Instrument::instrument(
                async move { wakes.stamp(wake, caller).await },
                self.span.clone(),
            ));
        }
        let evidence = self.usage.evidence();
        if let Some(id) = self.usage.request_id() {
            self.span.record("gen_ai.response.id", id.as_str());
        }
        // A provider's own word for why it stopped; anything else it sent
        // there stays off the span.
        if let Some(reason) = self
            .usage
            .stop_reason()
            .filter(|reason| lazy_regex::regex_is_match!(r"^[A-Za-z_]{1,32}$", reason))
        {
            self.span.record("gen_ai.response.finish_reasons", reason);
        }
        match evidence {
            UsageEvidence::Reported(tokens) => {
                let count = |value: u64| i64::try_from(value).unwrap_or(i64::MAX);
                self.span.record(
                    "gen_ai.usage.input_tokens",
                    count(tokens.input() + tokens.cache_read() + tokens.cache_write()),
                );
                self.span.record(
                    "gen_ai.usage.output_tokens",
                    count(tokens.output() + tokens.reasoning()),
                );
                self.span.record(
                    "gen_ai.usage.cache_read.input_tokens",
                    count(tokens.cache_read()),
                );
                self.span.record(
                    "gen_ai.usage.cache_creation.input_tokens",
                    count(tokens.cache_write()),
                );
                let label = match price_call(
                    &self.model.routed_id(),
                    ModelSpeed::Standard,
                    self.usage.delivered_speed(),
                    tokens,
                ) {
                    Ok(priced) => {
                        self.span
                            .record("brain.pricing_id", priced.pricing_id.as_str());
                        self.recorder.record(
                            self.context
                                .clone()
                                .into_event(priced.pricing_id, priced.amount),
                        );
                        "reported"
                    }
                    Err(error) => {
                        tracing::error!(parent: &self.span, error = ?error, "a brain call's usage has no price");
                        "unpriced"
                    }
                };
                self.span.record("brain.usage", label);
            }
            UsageEvidence::Missing(reason) => {
                self.span.record("brain.usage", missing(reason));
            }
        }

        let Some((tracking, invocation)) = self.tracked.take() else {
            return;
        };
        let finalize = FinalizeInvocation {
            invocation_id: invocation.invocation_id,
            occurred_at: Utc::now(),
            provider_request_id: self.usage.request_id().cloned(),
            outcome: self.usage.outcome(),
            usage: evidence,
        };
        self.tasks.spawn(tracing::Instrument::instrument(
            track_finish(tracking, invocation, finalize),
            self.span.clone(),
        ));
    }
}

fn missing(reason: UnresolvedReason) -> &'static str {
    match reason {
        UnresolvedReason::Interrupted => "interrupted",
        UnresolvedReason::UsageNotReported => "not_reported",
        UnresolvedReason::UnsupportedDimensions => "unsupported",
    }
}

async fn track_begin(
    recorder: &Arc<dyn UsageRecorder>,
    caller: &BrainCaller,
    model: BrainModel,
    run: RunId,
) -> Option<(Arc<dyn UsageTracking>, TrackedInvocation)> {
    let tracking = recorder.tracking()?;
    let provider_model = ProviderModel::new(model.provider().name(), model.wire_id())
        .inspect_err(
            |error| tracing::error!(error = ?error, "a brain model has no tracking identity"),
        )
        .ok()?;
    let invocation = TrackedInvocation {
        run_id: run,
        invocation_id: InvocationId::new(),
        user: caller.agent.clone(),
        feature: AiFeature::AgentSession,
        entity: None,
        model: provider_model,
        occurred_at: Utc::now(),
    };
    let _ = tracking
        .begin(invocation.clone())
        .await
        .inspect_err(|error| {
            tracing::error!(error = ?error, "usage observation begin failed; the call continues");
        });
    Some((tracking, invocation))
}

/// Deliver the observation, beginning it again in case the first begin was
/// lost: both writes are idempotent on the invocation id.
async fn track_finish(
    tracking: Arc<dyn UsageTracking>,
    invocation: TrackedInvocation,
    evidence: FinalizeInvocation,
) {
    for _ in 0..TRACKING_TRIES {
        let delivered = match tracking.begin(invocation.clone()).await {
            Ok(_) => {
                tracking
                    .finalize(evidence.clone(), CallDiagnostics::default())
                    .await
            }
            Err(error) => Err(error),
        };
        match delivered {
            Ok(_) => return,
            Err(error) => {
                tracing::error!(error = ?error, invocation_id = ?invocation.invocation_id, "usage observation delivery failed");
            }
        }
    }
}
