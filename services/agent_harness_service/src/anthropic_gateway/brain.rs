//! Agent teammates' brains call the gateway with the agent's own Macro API
//! key under `/brain/anthropic/*`; usage is billed to the agent's creator,
//! kept per agent.

use std::{future::Future, pin::Pin, sync::Arc};

use agent_credentials::AgentCreators;
use agent_credentials::rollout::PgAgentCreators;
use ai_usage_core::AiFeature;
use axum::http::{
    HeaderMap, HeaderValue, StatusCode,
    header::{HeaderName, RETRY_AFTER},
};
use axum::response::Response;
use axum_extra::headers::{Authorization, HeaderMapExt, authorization::Bearer};
use computer_screen_core::service::Hold;
use feature_flags_core::FeatureFlags;
use {ai_billing_core::AiAdmissionService, ai_billing_core::DenyReason};
use {brain_gateway_core::rejection::REFUSAL_HEADER, brain_gateway_core::rejection::RefusalCode};

use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use user_api_key_outbound::pg_user_api_keys_repo::PgUserApiKeysRepo;
use uuid::Uuid;
use {user_api_key_core::models::UserApiKey, user_api_key_core::ports::UserApiKeysRepo};

/// An authenticated agent teammate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BrainCaller {
    /// The agent account the key belongs to.
    pub(crate) user_id: MacroUserIdStr<'static>,
    /// The agent's team.
    pub(crate) team_id: Uuid,
    /// Who its model calls are billed to, as their own AI usage: its creator,
    /// or its team's owner when the creator's account is gone (as the
    /// rollout follows, `agent_credentials::rollout`).
    pub(crate) payer: MacroUserIdStr<'static>,
}

/// Why a brain could not be let through.
#[derive(Debug, thiserror::Error)]
pub(crate) enum BrainLookupError {
    /// The lookup failed.
    #[error("brain lookup failed: {0:?}")]
    Failed(rootcause::Report),
    /// A person still drives the agent's computer after the hold's bound;
    /// the brain retries after `retry_after`.
    #[error("a person is driving the agent's computer")]
    Held { retry_after: std::time::Duration },
}

impl From<rootcause::Report> for BrainLookupError {
    fn from(report: rootcause::Report) -> Self {
        Self::Failed(report)
    }
}

/// A boxed lookup, so the gateway can hold any authenticator.
pub(crate) type BrainLookup<'a> =
    Pin<Box<dyn Future<Output = Result<Option<BrainCaller>, BrainLookupError>> + Send + 'a>>;

/// Resolves a presented key to an agent teammate.
pub(crate) trait BrainAuthenticator: Send + Sync + 'static {
    /// The agent teammate a live key belongs to; `None` for any other key.
    fn authenticate<'a>(&'a self, key: &'a str) -> BrainLookup<'a>;
}

/// How long a brain request waits for a person to hand the agent's computer
/// back before it is answered 503 with `Retry-After`.
pub(crate) const HOLD_BOUND: std::time::Duration = std::time::Duration::from_secs(5 * 60);
/// What a held brain is told to wait before retrying.
pub(crate) const HELD_RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(10);

/// Holds the `/brain/*` requests that drive an agent's computer (CAPTCHA
/// solving and its model) while a person drives it: wraps the authenticator
/// those routes use. Replies, calls and the rest of the agent keep running;
/// its runtime refuses computer use meanwhile (`guest_screen.rs`). Keyed by
/// the agent's user id.
/// A shutdown answers held requests at once, with the same `Retry-After`:
/// a deploy stops sooner than the hold's bound.
pub(crate) struct HeldBrains {
    inner: Arc<dyn BrainAuthenticator>,
    screens: Arc<crate::computers::screen::Screens>,
    shutdown: tokio_util::sync::CancellationToken,
}

impl HeldBrains {
    pub(crate) fn new(
        inner: Arc<dyn BrainAuthenticator>,
        screens: Arc<crate::computers::screen::Screens>,
        shutdown: tokio_util::sync::CancellationToken,
    ) -> Self {
        Self {
            inner,
            screens,
            shutdown,
        }
    }
}

impl BrainAuthenticator for HeldBrains {
    fn authenticate<'a>(&'a self, key: &'a str) -> BrainLookup<'a> {
        Box::pin(async move {
            let Some(caller) = self.inner.authenticate(key).await? else {
                return Ok(None);
            };
            let held = tokio::select! {
                held = self.screens.hold_agent(&caller.user_id, HOLD_BOUND) => held,
                () = self.shutdown.cancelled() => Ok(Hold::TimedOut),
            };
            match held.map_err(|error| rootcause::report!("{error:?}"))? {
                Hold::Free | Hold::Released { .. } => Ok(Some(caller)),
                Hold::TimedOut => Err(BrainLookupError::Held {
                    retry_after: HELD_RETRY_AFTER,
                }),
            }
        })
    }
}

type Evaluate =
    dyn Fn(MacroUserIdStr<'static>) -> Pin<Box<dyn Future<Output = bool> + Send>> + Send + Sync;

/// `enable-agent-teammates` for the agent's creator
/// ([`agent_credentials::rollout`]). No provider, no creator, a failed load
/// or the flag off all refuse the brain route.
#[derive(Clone, Default)]
pub(crate) struct BrainRollout {
    evaluate: Option<Arc<Evaluate>>,
}

impl BrainRollout {
    pub(crate) fn new<Creators, Flags>(creators: Creators, flags: Flags) -> Self
    where
        Creators: AgentCreators + 'static,
        Flags: FeatureFlags + 'static,
    {
        let creators = Arc::new(creators);
        let flags = Arc::new(flags);
        Self {
            evaluate: Some(Arc::new(move |agent| {
                let creators = Arc::clone(&creators);
                let flags = Arc::clone(&flags);
                Box::pin(async move {
                    agent_credentials::agent_teammates_enabled(
                        creators.as_ref(),
                        Some(flags.as_ref()),
                        &agent,
                    )
                    .await
                })
            })),
        }
    }

    /// Every agent is enabled: only `brain_bench`, which has no flags.
    #[cfg(feature = "brain-bench")]
    pub(crate) fn always_on() -> Self {
        Self {
            evaluate: Some(Arc::new(|_| Box::pin(async { true }))),
        }
    }

    pub(crate) async fn enabled(&self, agent: &MacroUserIdStr<'static>) -> bool {
        let Some(evaluate) = &self.evaluate else {
            return false;
        };
        evaluate(agent.clone()).await
    }
}

/// What the brain routes outside `/brain/anthropic` check before serving an
/// agent: its key, `enable-agent-teammates` for its creator, and admission to
/// spend Macro credits, whose refusal for credits pauses the teammate.
#[derive(Clone)]
pub(crate) struct BrainAccess {
    pub(crate) brains: Arc<dyn BrainAuthenticator>,
    pub(crate) rollout: BrainRollout,
    pub(crate) admission: Arc<dyn AiAdmissionService>,
    pub(crate) credit_pauses: Arc<dyn crate::teammates::CreditPauseRecorder>,
}

/// Why [`BrainAccess::authorize`] turned an agent away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BrainRefusal {
    /// No key, or not a live agent's: 401.
    Unauthenticated,
    /// Agent teammates are off for it: 403.
    Forbidden,
    /// Its payer is out of AI credits: 403, coded `out_of_ai_credits`.
    OutOfAiCredits(DenyReason),
    /// A lookup failed: 503.
    Unavailable,
    /// A person drives the agent's computer past the hold's bound: 503, to
    /// retry after `retry_after`.
    Held { retry_after: std::time::Duration },
}

impl BrainRefusal {
    pub(crate) fn status(self) -> StatusCode {
        match self {
            Self::Unauthenticated => StatusCode::UNAUTHORIZED,
            Self::Forbidden | Self::OutOfAiCredits(_) => StatusCode::FORBIDDEN,
            Self::Unavailable | Self::Held { .. } => StatusCode::SERVICE_UNAVAILABLE,
        }
    }

    /// The message of an out-of-credits refusal: the stable code first, so
    /// a runtime matches it, never the words.
    pub(crate) fn out_of_credits_message(reason: DenyReason) -> String {
        RefusalCode::OutOfAiCredits.message(reason.message())
    }

    /// Adds `Retry-After` when the agent is held, and the refusal's code
    /// header when its payer is out of credits.
    pub(crate) fn with_headers(self, mut response: Response) -> Response {
        match self {
            Self::Held { retry_after } => {
                response
                    .headers_mut()
                    .insert(RETRY_AFTER, HeaderValue::from(retry_after.as_secs()));
            }
            Self::OutOfAiCredits(_) => {
                response.headers_mut().insert(
                    HeaderName::from_static(REFUSAL_HEADER),
                    HeaderValue::from_static(RefusalCode::OutOfAiCredits.as_str()),
                );
            }
            Self::Unauthenticated | Self::Forbidden | Self::Unavailable => {}
        }
        response
    }
}

impl BrainAccess {
    /// The agent behind the bearer key. These routes drive the computer: the
    /// authenticator is wrapped by [`HeldBrains`], so a take-over holds them.
    pub(crate) async fn authorize(&self, headers: &HeaderMap) -> Result<BrainCaller, BrainRefusal> {
        let bearer = headers
            .typed_get::<Authorization<Bearer>>()
            .ok_or(BrainRefusal::Unauthenticated)?;
        self.authorize_key(bearer.token()).await
    }

    /// The agent `key` belongs to, checked as [`Self::authorize`] checks a
    /// bearer key.
    pub(crate) async fn authorize_key(&self, key: &str) -> Result<BrainCaller, BrainRefusal> {
        let brain = self
            .brains
            .authenticate(key)
            .await
            .map_err(|error| match error {
                BrainLookupError::Held { retry_after } => BrainRefusal::Held { retry_after },
                BrainLookupError::Failed(report) => {
                    tracing::error!(error = ?report, "could not authenticate a brain");
                    BrainRefusal::Unavailable
                }
            })?
            .ok_or(BrainRefusal::Unauthenticated)?;
        if !self.rollout.enabled(&brain.user_id).await {
            return Err(BrainRefusal::Forbidden);
        }

        if let Err(error) = self
            .admission
            .admit(&brain.payer, AiFeature::AgentSession)
            .await
        {
            return Err(
                match crate::teammates::refused_for_credits(
                    self.credit_pauses.as_ref(),
                    &brain.user_id,
                    &brain.payer,
                    error,
                )
                .await
                {
                    Some(reason) => BrainRefusal::OutOfAiCredits(reason),
                    None => BrainRefusal::Unavailable,
                },
            );
        }
        Ok(brain)
    }
}

/// Keys from `user_api_key`; each agent's team and payer from
/// [`PgAgentCreators::seat_of`], the creator rule rollout answers to too.
pub(crate) struct PgBrainAuthenticator {
    keys: PgUserApiKeysRepo,
    seats: PgAgentCreators,
}

impl PgBrainAuthenticator {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self {
            keys: PgUserApiKeysRepo::new(pool.clone()),
            seats: PgAgentCreators::new(pool),
        }
    }
}

impl BrainAuthenticator for PgBrainAuthenticator {
    fn authenticate<'a>(&'a self, key: &'a str) -> BrainLookup<'a> {
        Box::pin(async move {
            let Some(user_id) = self
                .keys
                .find_user_id_by_key(&UserApiKey::from_raw(key))
                .await
                .map_err(|error| rootcause::Report::new(error).into_dynamic())?
            else {
                return Ok(None);
            };
            let Some(seat) = self.seats.seat_of(&user_id).await? else {
                return Ok(None);
            };
            Ok(Some(BrainCaller {
                user_id,
                team_id: seat.team_id,
                payer: seat.creator,
            }))
        })
    }
}

#[cfg(test)]
mod test;
