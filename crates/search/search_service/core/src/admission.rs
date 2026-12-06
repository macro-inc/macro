//! When a unified search may run: an API-key search first draws on its
//! account's allowance, then every search waits for its caller's turn.
//!
//! A limited API key is refused before it waits, and each step records on the
//! current span how it ended, so a refused or queued search can be told apart
//! from a slow one.

use crate::search_allowance::{AllowanceDraw, SearchTokenBuckets, draw_api_key_search};
use crate::search_lanes::{LaneTurn, SearchCaller, SearchLanes};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};

/// Why a search was not let in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdmissionRefusal {
    /// The caller's other searches held every slot of its lane until the wait
    /// ran out.
    Busy,
    /// The account's user API keys used their search allowance; the next
    /// search is allowed after `retry_after_seconds`.
    RateLimited {
        /// Whole seconds, at least one, until the account may search again.
        retry_after_seconds: u64,
    },
}

/// Let one search in: draw on `allowance_account`'s API-key allowance when it
/// is given, then wait for `caller`'s turn. The turn is held until the search
/// ends.
pub async fn admit(
    lanes: &SearchLanes,
    buckets: &dyn SearchTokenBuckets,
    caller: SearchCaller,
    allowance_account: Option<&MacroUserId<Lowercase<'_>>>,
) -> Result<LaneTurn, AdmissionRefusal> {
    if let Some(account) = allowance_account {
        draw_search_allowance(buckets, account).await?;
    }
    take_search_turn(lanes, caller).await
}

/// Wait for the caller's turn to search, recording on the current span which
/// lane it waited in, how long, and whether it got a turn.
pub async fn take_search_turn(
    lanes: &SearchLanes,
    caller: SearchCaller,
) -> Result<LaneTurn, AdmissionRefusal> {
    tracing::Span::current().record("search.lane", caller.lane_kind());
    let turn = lanes.take_turn(caller).await;
    let (waited, outcome) = match &turn {
        Ok(turn) if turn.queued => (turn.waited, "queued"),
        Ok(turn) => (turn.waited, "immediate"),
        Err(refusal) => (refusal.waited, "refused"),
    };
    let waited_ms = u64::try_from(waited.as_millis()).unwrap_or(u64::MAX);
    let span = tracing::Span::current();
    span.record("search.lane_wait_ms", waited_ms);
    span.record("search.lane_outcome", outcome);
    turn.map_err(|_| {
        tracing::warn!(
            waited_ms,
            "search refused: the caller's searches kept every slot busy"
        );
        AdmissionRefusal::Busy
    })
}

/// Draw an API-key search from its account's allowance, recording on the
/// current span how the draw ended, how many searches are left and how long
/// the bucket took to answer.
pub async fn draw_search_allowance(
    buckets: &dyn SearchTokenBuckets,
    account: &MacroUserId<Lowercase<'_>>,
) -> Result<(), AdmissionRefusal> {
    let started = tokio::time::Instant::now();
    let draw = draw_api_key_search(buckets, account).await;
    let waited_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let span = tracing::Span::current();
    span.record("search.rate_limit_wait_ms", waited_ms);
    span.record("search.rate_limit", draw.label());
    if let Some(remaining) = draw.remaining() {
        span.record("search.rate_limit_remaining", remaining);
    }

    match draw {
        AllowanceDraw::Limited { retry_after } => {
            let retry_after_seconds = retry_after.as_millis().div_ceil(1000).max(1);
            Err(AdmissionRefusal::RateLimited {
                retry_after_seconds: u64::try_from(retry_after_seconds).unwrap_or(u64::MAX),
            })
        }
        AllowanceDraw::Allowed { .. } | AllowanceDraw::Unavailable => Ok(()),
    }
}
