//! Waking an agent teammate's computer for something the teammate must hear
//! about. [`messages`] handles messages and mentions from `macro.messages`,
//! credential and vault access answers from `macro.passwords`, and approval
//! answers from `macro.agent_approvals`. The internal route also accepts
//! explicit wake requests.
//!
//! - `POST /internal/computers/agents/{user_id}/wake` `{"cause": "mail_received"}`:
//!   internal callers only (the internal API key). Answers 202
//!   `{"outcome": "awake" | "woken" | "waiting" | "not_a_computer"}` without
//!   waiting for the computer's guest daemon; the teammate catches up on what it
//!   missed once its event streams reopen.
//!
//! Wakes of one teammate while one is in flight share it, so a burst of
//! messages costs one restore. Each wake runs in a task of its own: a caller
//! that gives up (a timeout, a dropped request) never abandons a restore the
//! operator already admitted.

pub(crate) mod messages;

#[cfg(test)]
mod test;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use axum::extract::{FromRef, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use futures::FutureExt as _;
use futures::future::{BoxFuture, Shared};
use hosted_runtimes_core::operator::AgentWake;
use hosted_runtimes_core::service::ComputerError;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use tracing::Instrument as _;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::require_internal,
};

use super::Operator;

/// What a teammate is woken to hear about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::IntoStaticStr)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub(crate) enum WakeCause {
    /// A message in a direct message or a thread it is in.
    ChannelMessage,
    /// A message that mentions it.
    Mention,
    /// Mail to its mailbox.
    MailReceived,
    /// Its payer, out of AI credits when it was refused, can spend again.
    UsageRestored,
    /// A person answered its credential request card.
    CredentialRequestAnswered,
    /// A person resolved its vault access request.
    PasswordAccessResolved,
    /// A person answered its approval request card.
    ApprovalAnswered,
}

/// What the wake found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::IntoStaticStr)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
enum AgentWakeOutcome {
    /// No live computer runs this user as its agent.
    NotAComputer,
    /// The computer was not hibernated.
    Awake,
    /// The computer was restored now.
    Woken,
    /// Its host has no room yet; it is woken once it has.
    Waiting,
}

/// The route's body.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WakeRequest {
    /// What the teammate is woken to hear about.
    cause: WakeCause,
}

/// The route's answer.
#[derive(Debug, Serialize, Deserialize)]
struct WakeResponse {
    /// What the wake found.
    outcome: AgentWakeOutcome,
}

/// Wakes the computer that runs an agent teammate: the computer operator.
pub trait AgentWaker: Send + Sync + 'static {
    /// [`Operator::wake_agent`].
    fn wake_agent(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<AgentWake, ComputerError>> + Send;
}

impl AgentWaker for Operator {
    fn wake_agent(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<AgentWake, ComputerError>> + Send {
        Operator::wake_agent(self, agent)
    }
}

type SharedWake = Shared<BoxFuture<'static, Result<AgentWake, Arc<ComputerError>>>>;

struct InFlight {
    id: u64,
    wake: SharedWake,
}

/// [`AgentWaker`] calls for the same teammate, coalesced: a call while one is
/// in flight shares its result. A finished wake is not remembered, so the
/// next call asks the operator again (a computer can hibernate any time).
pub struct CoalescedWaker<Waker = Operator> {
    waker: Arc<Waker>,
    in_flight: Arc<Mutex<HashMap<MacroUserIdStr<'static>, InFlight>>>,
    next: AtomicU64,
}

impl<Waker: AgentWaker> CoalescedWaker<Waker> {
    /// Coalesce `waker`'s calls.
    pub fn new(waker: Arc<Waker>) -> Self {
        Self {
            waker,
            in_flight: Arc::new(Mutex::new(HashMap::new())),
            next: AtomicU64::new(0),
        }
    }

    /// Wake `agent`'s computer for `cause`, or share a wake of it in flight.
    #[tracing::instrument(
        name = "computer.wake_for_event",
        skip_all,
        fields(cause = <&'static str>::from(cause), coalesced = tracing::field::Empty, outcome = tracing::field::Empty, otel.status_code = tracing::field::Empty)
    )]
    pub async fn wake(
        &self,
        agent: &MacroUserIdStr<'static>,
        cause: WakeCause,
    ) -> Result<AgentWake, Arc<ComputerError>> {
        let (wake, coalesced) = self.shared_wake(agent);
        let outcome = wake.await;
        let span = tracing::Span::current();
        span.record("coalesced", coalesced);
        match &outcome {
            Ok(outcome) => {
                span.record("outcome", <&'static str>::from(*outcome));
            }
            Err(error) => {
                span.record("otel.status_code", "ERROR");
                tracing::warn!(error = ?error, "could not wake an agent teammate's computer");
            }
        }
        outcome
    }

    /// The wake in flight for `agent`, started now if there was none, and
    /// whether it was already there.
    fn shared_wake(&self, agent: &MacroUserIdStr<'static>) -> (SharedWake, bool) {
        let mut in_flight = lock(&self.in_flight);
        if let Some(entry) = in_flight.get(agent) {
            return (entry.wake.clone(), true);
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let waker = Arc::clone(&self.waker);
        let registry = Arc::clone(&self.in_flight);
        let owned = agent.clone();
        // The map's lock is held until the entry is in, so the task's own
        // removal always finds it.
        let task = tokio::spawn(
            async move {
                let outcome = waker.wake_agent(&owned).await.map_err(Arc::new);
                let mut in_flight = lock(&registry);
                if in_flight.get(&owned).is_some_and(|entry| entry.id == id) {
                    in_flight.remove(&owned);
                }
                outcome
            }
            .instrument(tracing::Span::current()),
        );
        let wake = async move {
            task.await.unwrap_or_else(|error| {
                Err(Arc::new(ComputerError::Internal(rootcause::report!(
                    "the wake's task ended: {error}"
                ))))
            })
        }
        .boxed()
        .shared();
        in_flight.insert(
            agent.clone(),
            InFlight {
                id,
                wake: wake.clone(),
            },
        );
        (wake, false)
    }
}

/// The map's critical sections only insert and remove, so a poisoned lock
/// still holds a whole map: it is used, and the panic that poisoned it said.
fn lock<Value>(mutex: &Mutex<Value>) -> std::sync::MutexGuard<'_, Value> {
    mutex.lock().unwrap_or_else(|poisoned| {
        tracing::error!("the in-flight wakes' lock was poisoned by a panic; using it");
        poisoned.into_inner()
    })
}

struct WakeState<Waker, Auth> {
    waker: Arc<CoalescedWaker<Waker>>,
    authorization_state: MacroAuthorizationState<Auth>,
}

impl<Waker, Auth> Clone for WakeState<Waker, Auth> {
    fn clone(&self) -> Self {
        Self {
            waker: Arc::clone(&self.waker),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Waker, Auth> FromRef<WakeState<Waker, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &WakeState<Waker, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// The wake route over `waker`.
pub fn router<Waker: AgentWaker, Auth: MacroAuthorizationService>(
    waker: Arc<CoalescedWaker<Waker>>,
    authorization_state: MacroAuthorizationState<Auth>,
) -> Router {
    let auth = authorization_state.clone();
    Router::new()
        .route(
            "/internal/computers/agents/{user_id}/wake",
            post(wake_agent::<Waker, Auth>).layer(require_internal(auth)),
        )
        .with_state(WakeState {
            waker,
            authorization_state,
        })
}

/// The wire form of what the operator found.
fn outcome_of(wake: AgentWake) -> AgentWakeOutcome {
    match wake {
        AgentWake::NotAComputer => AgentWakeOutcome::NotAComputer,
        AgentWake::Awake => AgentWakeOutcome::Awake,
        AgentWake::Woken => AgentWakeOutcome::Woken,
        AgentWake::Waiting => AgentWakeOutcome::Waiting,
    }
}

async fn wake_agent<Waker: AgentWaker, Auth: MacroAuthorizationService>(
    State(state): State<WakeState<Waker, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path(user_id): Path<String>,
    Json(request): Json<WakeRequest>,
) -> Response {
    let Ok(agent) = MacroUserIdStr::try_from(user_id) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "message": "user_id is not a Macro user id" })),
        )
            .into_response();
    };
    match state.waker.wake(&agent, request.cause).await {
        Ok(outcome) => (
            StatusCode::ACCEPTED,
            Json(WakeResponse {
                outcome: outcome_of(outcome),
            }),
        )
            .into_response(),
        Err(error) => {
            let status = if error.is_storage_unavailable() {
                StatusCode::SERVICE_UNAVAILABLE
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };
            (
                status,
                Json(serde_json::json!({ "message": "could not wake the agent's computer" })),
            )
                .into_response()
        }
    }
}
