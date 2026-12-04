//! `POST /brain/proxy/usage`: telemetry for the bytes an agent teammate's
//! browser moved through its proxy pool.
//!
//! The agent's computer runs the forwarder (gost) and reports its running
//! total of bytes (both directions) per forwarder run. The route records the
//! total on a span and adds the growth since the run's last report to the
//! `ahs.proxy.bytes` counter. The pool is flat-rate, so nothing is priced,
//! billed or written to `ai_usage`.
//!
//! The last total per run is held in memory: after a restart, or on another
//! replica, a run's bytes can be counted again. The exact figure is the
//! largest `proxy.reported_bytes` per session on the spans.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use opentelemetry::metrics::Counter;
use serde::Deserialize;
use tracing::{Instrument, field::Empty};
use uuid::Uuid;

use crate::anthropic_gateway::brain::{BrainAccess, BrainRefusal};

#[cfg(test)]
mod test;

/// A report is a UUID and a number.
const MAX_REQUEST_BYTES: usize = 1024;
/// A run that has not reported for this long is forgotten.
const RUN_IDLE: Duration = Duration::from_secs(60 * 60);

/// The largest total each run has reported.
struct Totals {
    runs: Mutex<HashMap<(String, Uuid), (u64, Instant)>>,
}

impl Totals {
    /// Takes `total` for the run and answers the bytes beyond the largest
    /// total it reported before.
    fn advance(&self, agent: &str, session: Uuid, total: u64, now: Instant) -> u64 {
        let mut runs = self
            .runs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        runs.retain(|_, (_, at)| now.duration_since(*at) < RUN_IDLE);
        let (reported, at) = runs.entry((agent.to_owned(), session)).or_insert((0, now));
        *at = now;
        let new_bytes = total.saturating_sub(*reported);
        *reported = (*reported).max(total);
        new_bytes
    }
}

/// The proxy usage route's state.
pub(crate) struct ProxyGateway {
    access: BrainAccess,
    totals: Totals,
    bytes: Counter<u64>,
}

impl ProxyGateway {
    pub(crate) fn new(access: BrainAccess) -> Self {
        Self {
            access,
            totals: Totals {
                runs: Mutex::default(),
            },
            bytes: opentelemetry::global::meter("agent_harness_service")
                .u64_counter("ahs.proxy.bytes")
                .with_description("Bytes agent browsers moved through their proxy pool")
                .with_unit("By")
                .build(),
        }
    }
}

pub(crate) fn router(gateway: ProxyGateway) -> Router {
    Router::new()
        .route("/brain/proxy/usage", post(usage))
        .with_state(Arc::new(gateway))
        .layer(
            macro_tower_layers::MacroRequestIdAndTracingLayer::new(Duration::from_millis(200))
                .into_inner(),
        )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UsageReport {
    /// One forwarder run's id, minted when it starts.
    session_id: Uuid,
    /// Bytes moved since that run started, both directions.
    total_bytes: u64,
}

async fn usage(
    State(gateway): State<Arc<ProxyGateway>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let span = tracing::info_span!(
        "proxy_gateway.usage",
        proxy.reported_bytes = Empty,
        proxy.new_bytes = Empty,
        proxy.session_id = Empty,
        agent.user.id = Empty,
        agent.team.id = Empty,
    );
    async {
        let brain = match gateway.access.authorize(&headers).await {
            Ok(brain) => brain,
            Err(refused) => return refused_brain(refused),
        };
        let span = tracing::Span::current();
        let agent = agent_credentials::telemetry_id(brain.user_id.as_ref());
        span.record("agent.user.id", agent.as_str());
        span.record("agent.team.id", tracing::field::display(brain.team_id));

        if body.len() > MAX_REQUEST_BYTES {
            return error(StatusCode::PAYLOAD_TOO_LARGE, "the request is too large");
        }
        let Ok(report) = serde_json::from_slice::<UsageReport>(&body) else {
            return error(StatusCode::BAD_REQUEST, "send {sessionId, totalBytes}");
        };
        span.record(
            "proxy.session_id",
            tracing::field::display(report.session_id),
        );
        span.record("proxy.reported_bytes", report.total_bytes);

        let new_bytes = gateway.totals.advance(
            brain.user_id.as_ref(),
            report.session_id,
            report.total_bytes,
            Instant::now(),
        );
        span.record("proxy.new_bytes", new_bytes);
        if new_bytes > 0 {
            gateway.bytes.add(new_bytes, &[]);
        }
        StatusCode::NO_CONTENT.into_response()
    }
    .instrument(span)
    .await
}

fn refused_brain(refused: BrainRefusal) -> Response {
    let message = match refused {
        BrainRefusal::Held { .. } => {
            "a person is driving the agent's computer; retry after they hand it back"
        }
        BrainRefusal::Unauthenticated
        | BrainRefusal::Forbidden
        | BrainRefusal::OutOfAiCredits(_)
        | BrainRefusal::Unavailable => "the agent may not report proxy usage",
    };
    refused.with_headers(error(refused.status(), message))
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(serde_json::json!({ "error": message }))).into_response()
}
