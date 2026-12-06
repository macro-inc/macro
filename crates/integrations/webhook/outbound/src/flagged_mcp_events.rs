//! The MCP Events rollout read from per-user PostHog flags.
//!
//! Every delivery asks it, so each user's answer is remembered for
//! [`DECISION_LIFETIME`]: a process loads one user's flags at most once per
//! lifetime, and concurrent asks for one user share that load. A failed load
//! is remembered too, so a slow or unavailable PostHog costs one timeout per
//! user per lifetime, and the user is treated as off meanwhile.

#[cfg(test)]
#[path = "flagged_mcp_events_test.rs"]
mod test;

use feature_flags_core::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::OnceCell;
use tokio::time::Instant;
use webhook_core::mcp::ports::{McpEventsAccess, McpEventsRollout, McpRolloutUnavailable};

/// Per-user PostHog flag that turns MCP Events on.
pub const MCP_EVENTS_FLAG: &str = "enable-mcp-events";
/// Per-user PostHog flag that also turns on ChatGPT's profile.
pub const MCP_EVENTS_CHATGPT_FLAG: &str = "enable-mcp-events-chatgpt";

/// How long one user's answer is used. Turning a user off stops their
/// deliveries within this.
pub const DECISION_LIFETIME: Duration = Duration::from_secs(30);

/// [`McpEventsRollout`] from each user's PostHog flags, both read in one
/// load. A missing flag is off, unless [`Self::with_on_without_flag`] says
/// otherwise. Clones share the remembered answers.
pub struct FlaggedMcpEvents<F> {
    flags: Arc<F>,
    on_without_flag: bool,
    decisions: Arc<Mutex<Decisions>>,
}

impl<F> Clone for FlaggedMcpEvents<F> {
    fn clone(&self) -> Self {
        Self {
            flags: self.flags.clone(),
            on_without_flag: self.on_without_flag,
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
    fn is_current(&self, now: Instant) -> bool {
        now.duration_since(self.started) < DECISION_LIFETIME
    }
}

impl<F> FlaggedMcpEvents<F> {
    /// Read the rollout through `flags`; nothing is remembered yet.
    pub fn new(flags: F) -> Self {
        Self {
            flags: Arc::new(flags),
            on_without_flag: false,
            decisions: Arc::default(),
        }
    }

    /// Whether MCP Events is on while PostHog has no such flag, or can't be
    /// read: only on a local stack, which often has no working PostHog key.
    pub fn with_on_without_flag(mut self, enabled: bool) -> Self {
        self.on_without_flag = enabled;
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
            && decision.is_current(now)
        {
            return (decision.clone(), true);
        }
        // Dropping lapsed answers once per lifetime keeps the map to recent
        // users without a scan on every ask.
        if decisions.prune_at.is_none_or(|prune_at| prune_at <= now) {
            decisions
                .by_user
                .retain(|_, decision| decision.is_current(now));
            decisions.prune_at = Some(now + DECISION_LIFETIME);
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
            feature_flag.key = MCP_EVENTS_FLAG,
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
            .get_or_init(|| load(&*self.flags, self.on_without_flag, user_id))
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
    on_without_flag: bool,
    user_id: &MacroUserIdStr<'_>,
) -> Result<McpEventsAccess, McpRolloutUnavailable> {
    match flags.load(user_id).await {
        Ok(snapshot) => {
            let flag = |key| match snapshot.get(key) {
                Some(_) => snapshot.is_enabled(key),
                None => on_without_flag,
            };
            Ok(McpEventsAccess {
                events: flag(MCP_EVENTS_FLAG),
                chatgpt: flag(MCP_EVENTS_CHATGPT_FLAG),
            })
        }
        Err(error) if on_without_flag => {
            tracing::debug!(error = %error, "feature flags unavailable; mcp events on without their flag");
            Ok(McpEventsAccess::ON)
        }
        Err(error) => {
            tracing::warn!(
                error = %error,
                "could not read the mcp events flags; mcp events stay off"
            );
            Err(McpRolloutUnavailable)
        }
    }
}
