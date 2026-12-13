//! Which users hold a live MCP Events subscription, and to which event names,
//! kept in each process so ingestion resolves no audience for an event no
//! live subscription names, and fan-out spends no query on an audience that
//! holds no subscriber.

#[cfg(test)]
#[path = "live_subscribers_test.rs"]
mod test;

use super::models::MCP_EVENT_NAMES;
use super::ports::{McpSubscriptionError, McpSubscriptionRepo};
use std::collections::HashSet;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{Duration, Instant};

/// Most live subscriptions a refresh reads. With more, the user set is
/// unknown and fan-out queries for every audience, as it would without the
/// set; the event names stay known. The repository's SQL writes this limit
/// plus one as a literal.
pub const LIVE_SUBSCRIBERS_MAX_ROWS: usize = 10_000;

/// How long a loaded set is trusted. Refreshes come every 2 s and a failed one
/// forgets the set, so a set this old means a refresh is hanging; ingestion
/// then treats every event as wanted and fan-out queries for every audience,
/// rather than miss subscriptions made since.
pub const LIVE_SUBSCRIBERS_MAX_AGE: Duration = Duration::from_secs(5);

/// The users with a live subscription and the event names those
/// subscriptions can match, as of the last refresh. Cheap to clone; clones
/// share the set.
///
/// A subscription made in any process reaches the set on the next refresh
/// that starts after it commits, so its events until then pass unmatched:
/// up to one refresh interval plus that refresh's own time. A deleted or expired
/// one may linger until then; matching rereads every row it uses, so that
/// costs a query, never a delivery.
#[derive(Clone, Default)]
pub struct McpLiveSubscribers {
    state: Arc<RwLock<State>>,
}

#[derive(Default)]
enum State {
    /// No refresh has finished yet.
    #[default]
    NotLoaded,
    /// What a refresh that started at `at` read. `users` is `None` when more
    /// than [`LIVE_SUBSCRIBERS_MAX_ROWS`] subscriptions are live.
    Loaded {
        users: Option<Arc<HashSet<String>>>,
        events: Arc<HashSet<String>>,
        at: Instant,
    },
}

impl McpLiveSubscribers {
    /// The members of `audience` with a live subscription, or `None` when the
    /// set is not known (not loaded yet, too large, or too old), in which case
    /// every member must be matched.
    pub fn narrow(&self, audience: &[String]) -> Option<Vec<String>> {
        self.narrow_at(audience, Instant::now())
    }

    /// Whether a live subscription may match `event_name`: false only when a
    /// fresh set shows none names it. Unknown (not loaded or too old) wants
    /// every event.
    pub fn may_want(&self, event_name: &str) -> bool {
        self.may_want_at(event_name, Instant::now())
    }

    fn may_want_at(&self, event_name: &str, now: Instant) -> bool {
        match &*self.state.read().unwrap_or_else(PoisonError::into_inner) {
            State::Loaded { events, at, .. }
                if now.saturating_duration_since(*at) <= LIVE_SUBSCRIBERS_MAX_AGE =>
            {
                events.contains(event_name)
            }
            State::Loaded { .. } | State::NotLoaded => true,
        }
    }

    fn narrow_at(&self, audience: &[String], now: Instant) -> Option<Vec<String>> {
        let users = match &*self.state.read().unwrap_or_else(PoisonError::into_inner) {
            State::Loaded {
                users: Some(users),
                at,
                ..
            } if now.saturating_duration_since(*at) <= LIVE_SUBSCRIBERS_MAX_AGE => {
                Arc::clone(users)
            }
            State::Loaded { .. } | State::NotLoaded => return None,
        };
        Some(
            audience
                .iter()
                .filter(|user| users.contains(user.as_str()))
                .cloned()
                .collect(),
        )
    }

    /// Reload the set with one read. On failure the set is forgotten, so
    /// every event is wanted and fan-out matches every audience member until
    /// a refresh succeeds.
    ///
    /// Not spanned: it runs every few seconds in every replica, and a trace per
    /// round would be noise. A failure is the caller's to log.
    pub async fn refresh<R: McpSubscriptionRepo>(
        &self,
        repo: &R,
    ) -> Result<(), McpSubscriptionError> {
        // Taken before the read, so the set's age covers the query's time.
        let started = Instant::now();
        let live = match repo.list_live_subscribers(MCP_EVENT_NAMES).await {
            Ok(live) => live,
            Err(error) => {
                *self.state.write().unwrap_or_else(PoisonError::into_inner) = State::NotLoaded;
                return Err(McpSubscriptionError::internal(error));
            }
        };
        let users = (live.user_ids.len() <= LIVE_SUBSCRIBERS_MAX_ROWS)
            .then(|| Arc::new(live.user_ids.into_iter().collect()));
        *self.state.write().unwrap_or_else(PoisonError::into_inner) = State::Loaded {
            users,
            events: Arc::new(live.event_names.into_iter().collect()),
            at: started,
        };
        Ok(())
    }
}
