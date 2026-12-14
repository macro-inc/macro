//! The MCP Events rollout read from per-user PostHog flags.
//!
//! Every delivery asks it, so each user's answer is remembered for a
//! lifetime ([`DECISION_LIFETIME`] unless the service sets its flag
//! refresh): a process loads one user's flags at most once per lifetime,
//! and concurrent asks for one user share that load. A failed load is
//! remembered too, so a slow or unavailable PostHog costs one timeout per
//! user per lifetime, and the user is treated as off meanwhile.

#[cfg(test)]
#[path = "flagged_mcp_events_test.rs"]
mod test;

use feature_flags_core::{FeatureFlags, FlagRefresh};
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::OnceCell;
use tokio::time::Instant;
use webhook_core::mcp::ports::{McpEventsAccess, McpEventsRollout, McpRolloutUnavailable};

/// Per-user PostHog flag that turns MCP Events on.
pub const MCP_EVENTS_FLAG: feature_flags_core::Flag = feature_flags_core::flags::ENABLE_MCP_EVENTS;
/// Per-user PostHog flag that also turns on ChatGPT's profile.
pub const MCP_EVENTS_CHATGPT_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_MCP_EVENTS_CHATGPT;

/// How long one user's answer is used unless the service sets its flag refresh
/// ([`FlaggedMcpEvents::with_refresh`]). Turning a user off stops their
/// deliveries within this.
pub const DECISION_LIFETIME: Duration = Duration::from_secs(30);

/// [`McpEventsRollout`] from each user's PostHog flags (flagPig on a local
/// stack), both read in one load. Clones share the remembered answers.
pub struct FlaggedMcpEvents<F> {
    flags: Arc<F>,
    lifetime: Duration,
    decisions: Arc<Mutex<Decisions>>,
}

impl<F> Clone for FlaggedMcpEvents<F> {
    fn clone(&self) -> Self {
        Self {
            flags: self.flags.clone(),
            lifetime: self.lifetime,
            decisions: self.decisions.clone(),
        }
    }
}

#[derive(Default)]
struct Decisions {
    by_user: HashMap<String, Arc<Decision>>,
    /// When lapsed answers are next dropped; `None` until the first answer.
    prune_at: Option<Instant>,
}

/// One user's answer for one lifetime, filled by the first ask that needs
/// it; asks that arrive while it loads wait for the same answer.
struct Decision {
    started: Instant,
    answer: OnceCell<Result<McpEventsAccess, McpRolloutUnavailable>>,
}

impl Decision {
    fn is_current(&self, now: Instant, lifetime: Duration) -> bool {
        now.duration_since(self.started) < lifetime
    }
}

impl<F> FlaggedMcpEvents<F> {
    /// Read the rollout through `flags`; nothing is remembered yet.
    pub fn new(flags: F) -> Self {
        Self {
            flags: Arc::new(flags),
            lifetime: DECISION_LIFETIME,
            decisions: Arc::default(),
        }
    }

    /// Remember each answer as long as `refresh` says, as the service's other
    /// flag readers do (every 2 seconds on a local stack).
    pub fn with_refresh(mut self, refresh: FlagRefresh) -> Self {
        self.lifetime = refresh.or(DECISION_LIFETIME);
        self
    }

    fn decisions(&self) -> MutexGuard<'_, Decisions> {
        self.decisions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// This user's current decision, or a new empty one when it has none or
    /// it has lapsed, and whether it was current. The lock is never held
    /// across a load.
    fn decision(&self, user_id: &str) -> (Arc<Decision>, bool) {
        let now = Instant::now();
        let mut decisions = self.decisions();
        if let Some(decision) = decisions.by_user.get(user_id)
            && decision.is_current(now, self.lifetime)
        {
            return (decision.clone(), true);
        }
        // Dropping lapsed answers once per lifetime keeps the map to recent
        // users without a scan on every ask.
        if decisions.prune_at.is_none_or(|prune_at| prune_at <= now) {
            decisions
                .by_user
                .retain(|_, decision| decision.is_current(now, self.lifetime));
            decisions.prune_at = Some(now + self.lifetime);
        }
        let decision = Arc::new(Decision {
            started: now,
            answer: OnceCell::new(),
        });
        decisions
            .by_user
            .insert(user_id.to_owned(), decision.clone());
        (decision, false)
    }
}

impl<F: FeatureFlags + 'static> McpEventsRollout for FlaggedMcpEvents<F> {
    #[tracing::instrument(
        name = "mcp_events.rollout",
        skip_all,
        fields(
            feature_flag.key = MCP_EVENTS_FLAG.key(),
            cache_hit = tracing::field::Empty,
            enabled = tracing::field::Empty,
            chatgpt_enabled = tracing::field::Empty,
        )
    )]
    async fn access_for(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<McpEventsAccess, McpRolloutUnavailable> {
        let (decision, current) = self.decision(user_id.as_ref());
        let span = tracing::Span::current();
        span.record("cache_hit", current);
        let answer = *decision
            .answer
            .get_or_init(|| load(&*self.flags, user_id))
            .await;
        if let Ok(access) = answer {
            span.record("enabled", access.events);
            span.record("chatgpt_enabled", access.chatgpt);
        }
        answer
    }
}

/// One load of the user's flags.
async fn load<F: FeatureFlags>(
    flags: &F,
    user_id: &MacroUserIdStr<'_>,
) -> Result<McpEventsAccess, McpRolloutUnavailable> {
    match flags.load(user_id).await {
        Ok(snapshot) => Ok(McpEventsAccess {
            events: snapshot.is_enabled(MCP_EVENTS_FLAG),
            chatgpt: snapshot.is_enabled(MCP_EVENTS_CHATGPT_FLAG),
        }),
        Err(error) => {
            tracing::warn!(
                error = %error,
                "could not read the mcp events flags; mcp events stay off"
            );
            Err(McpRolloutUnavailable)
        }
    }
}
