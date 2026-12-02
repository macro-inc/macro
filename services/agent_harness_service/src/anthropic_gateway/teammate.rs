//! `/brain/anthropic` for agent teammates: who calls, the spending cap, and
//! the wake stamp at the answer's end.

use std::sync::Arc;

use axum::http::{HeaderMap, StatusCode};
use teammate_billing::domain::{
    models::WakeStamp,
    ports::{CapCall, CapRefusal, SpendingCap},
};
use tracing::{Instrument, Span};

use super::{Endpoint, Rejection, authenticate_brain, brain};

/// What serving agent teammates' brains under `/brain/anthropic` takes, all
/// of it.
pub(crate) struct AnthropicBrains {
    /// Who a brain key belongs to.
    pub(crate) authenticator: Arc<dyn brain::BrainAuthenticator>,
    /// Whether agent teammates are on for the calling agent.
    pub(crate) rollout: brain::BrainRollout,
    /// Where each brain message is stamped on its wake at the end of its
    /// answer, by the server's clock (its start is stamped by `cap`).
    pub(crate) wakes: Arc<dyn crate::teammates::WakeStamper>,
    /// The monthly spending cap every brain route asks; it stamps the
    /// message's wake.
    pub(crate) cap: Arc<dyn SpendingCap>,
    /// Where the answer's end stamp runs; shutdown waits for it.
    pub(crate) tasks: tokio_util::task::TaskTracker,
}

/// The teammate a brain call is from, admitted: its key, the rollout, the
/// wake it names, and for a message the spending cap. A message naming a
/// wake gets that wake stamped again when its answer ends.
pub(super) async fn admit(
    brains: &AnthropicBrains,
    headers: &HeaderMap,
    endpoint: Endpoint,
    span: &Span,
) -> Result<(brain::BrainCaller, Option<WakeStamp>), Rejection> {
    let brain = authenticate_brain(brains.authenticator.as_ref(), headers).await?;
    span.record(
        "agent.user.id",
        agent_credentials::telemetry_id(brain.user_id.as_ref()),
    );
    span.record("agent.team.id", tracing::field::display(brain.team_id));
    if !brains.rollout.enabled(&brain.user_id).await {
        return Err(Rejection::AGENT_TEAMMATES_OFF);
    }
    let wake = crate::teammates::named_wake(headers, chrono::Utc::now())
        .map_err(|_| Rejection::invalid_request(crate::teammates::BAD_WAKE))?;
    if let Some(wake) = wake {
        span.record("agent.wake.id", tracing::field::display(wake));
    }
    if endpoint != Endpoint::Messages {
        return Ok((brain, None));
    }
    brains
        .cap
        .check(CapCall {
            agent: &brain.user_id,
            team_id: brain.team_id,
            wake,
        })
        .await
        .map_err(Rejection::from_cap)?;
    let stamp = wake.map(|wake| WakeStamp {
        wake,
        agent: brain.user_id.clone(),
        team_id: brain.team_id,
    });
    Ok((brain, stamp))
}

/// The stamp a brain message's wake gets when its answer ends.
pub(super) struct EndStamp {
    wakes: Arc<dyn crate::teammates::WakeStamper>,
    stamp: WakeStamp,
    tasks: tokio_util::task::TaskTracker,
}

impl EndStamp {
    pub(super) fn new(brains: &AnthropicBrains, stamp: WakeStamp) -> Self {
        Self {
            wakes: Arc::clone(&brains.wakes),
            stamp,
            tasks: brains.tasks.clone(),
        }
    }

    /// Stamp it on the brain task tracker, in `span`.
    pub(super) fn spawn(self, span: &Span) {
        let Self {
            wakes,
            stamp,
            tasks,
        } = self;
        tasks.spawn(async move { wakes.stamp(stamp).await }.instrument(span.clone()));
    }
}

impl Rejection {
    /// The spending cap's refusal: 429 at a reached limit, a cap lifted next
    /// month or when the limit is raised; 503 when the limits could not be
    /// read (fail closed, briefly).
    fn from_cap(refusal: CapRefusal) -> Self {
        match refusal {
            CapRefusal::Reached => Self {
                status: StatusCode::TOO_MANY_REQUESTS,
                kind: "rate_limit_error",
                outcome: "teammate_budget_reached",
                retry_after_seconds: None,
                message: std::borrow::Cow::Borrowed(
                    "teammate_budget_reached: this teammate reached this month's spending limit; its team can raise it",
                ),
            },
            CapRefusal::Unavailable => Self {
                status: StatusCode::SERVICE_UNAVAILABLE,
                kind: "overloaded_error",
                outcome: "teammate_budget_unavailable",
                retry_after_seconds: Some(10),
                message: std::borrow::Cow::Borrowed(
                    "the teammate's spending limit could not be checked; retry",
                ),
            },
        }
    }
}
