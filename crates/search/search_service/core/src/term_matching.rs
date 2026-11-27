//! Which callers get dynamic multi-term matching on document content, and how
//! a search's terms match document content.

use macro_user_id::user_id::MacroUserIdStr;
use opensearch_types::search::documents::{DocumentTermMatching, MIN_TERMS_FOR_DYNAMIC_MATCHING};
use search_cursor_types::CursorTermMatching;

/// Per-caller rollout of dynamic multi-term matching.
// Object-safe so `SearchHandlerState` can hold it without a type parameter.
#[async_trait::async_trait]
pub trait TermMatchingRollout: Send + Sync + 'static {
    /// Return false when the rollout is off for `caller` or cannot be read.
    async fn dynamic_enabled_for(&self, caller: MacroUserIdStr<'_>) -> bool;
}

/// Decide how a search's terms match document content.
///
/// Dynamic matching changes which documents match, so it needs both the
/// request to ask for it (`requested`) and the rollout to allow the caller. A
/// request that does not ask (the SDK, AI tools) never reads the rollout, and
/// neither does a query too short for dynamic matching to change.
///
/// A later page runs the mode its first page ran (`first_page_mode`, carried
/// in the cursor) instead of reading the rollout again. Each process learns a
/// caller's rollout answer on its own, so asking again could switch the mode
/// between two pages of one search. The request still has to ask, so a cursor
/// changes nothing for the SDK or AI tools. For a request that does ask, the
/// cursor decides: the flag is a rollout switch for first pages, not an
/// access check, and a search already under way keeps its mode after the
/// flag changes.
pub async fn resolve_document_term_matching(
    rollout: &dyn TermMatchingRollout,
    caller: &str,
    requested: DocumentTermMatching,
    term_count: usize,
    first_page_mode: Option<CursorTermMatching>,
) -> DocumentTermMatching {
    if requested != DocumentTermMatching::Dynamic || term_count < MIN_TERMS_FOR_DYNAMIC_MATCHING {
        return DocumentTermMatching::All;
    }
    match first_page_mode {
        Some(CursorTermMatching::All) => return DocumentTermMatching::All,
        Some(CursorTermMatching::Dynamic) => return DocumentTermMatching::Dynamic,
        None => {}
    }
    let Ok(caller) = MacroUserIdStr::parse_from_str(caller) else {
        return DocumentTermMatching::All;
    };
    if rollout.dynamic_enabled_for(caller).await {
        DocumentTermMatching::Dynamic
    } else {
        DocumentTermMatching::All
    }
}

/// The mode to carry in the next page's cursor: the one this page ran, for a
/// search dynamic matching could apply to. Other searches always run strict,
/// so their cursors carry nothing and stay as they were.
pub fn term_matching_for_cursor(
    requested: DocumentTermMatching,
    term_count: usize,
    resolved: DocumentTermMatching,
) -> Option<CursorTermMatching> {
    if requested != DocumentTermMatching::Dynamic || term_count < MIN_TERMS_FOR_DYNAMIC_MATCHING {
        return None;
    }
    Some(match resolved {
        DocumentTermMatching::All => CursorTermMatching::All,
        DocumentTermMatching::Dynamic => CursorTermMatching::Dynamic,
    })
}
