//! The content source of a unified search: one OpenSearch query across every
//! content index the search reaches, with email hits checked against the
//! thread states the request asked for.

use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use opensearch_types::OpenSearchEntityType;
use opensearch_types::search::model::SearchHit;
use opensearch_types::search::unified::UnifiedSearchArgs;
use rootcause::Report;
use search_cursor_types::SearchCursorOption;

use crate::email_search::{EmailSearchService, EmailSearchSource, ThreadStates};
use crate::unified_page::{ContentHits, read_until_page_kept};

/// The index of searchable content across entity types.
pub trait ContentIndex: Send + Sync {
    /// Why a query failed.
    type Error: Send;

    /// One page of hits for `args`, from `args.cursor`, and where the next
    /// page resumes.
    fn search_unified(
        &self,
        args: UnifiedSearchArgs,
    ) -> impl Future<Output = Result<(Vec<SearchHit>, SearchCursorOption), Self::Error>> + Send;
}

/// Why the content source failed.
#[derive(Debug)]
pub enum ContentSearchError<IndexError> {
    /// The index query failed.
    Index(IndexError),
    /// The thread states of email hits could not be read.
    ThreadStates(Report),
}

/// Search `index` from `args.cursor`. When email hits must meet `states`,
/// keep only those whose thread does (see [`read_until_page_kept`]) and record
/// on the current span how many pages and threads that took.
pub async fn search_content<Index: ContentIndex, Source: EmailSearchSource>(
    index: &Index,
    email_search: &EmailSearchService<Source>,
    user_id: &MacroUserId<Lowercase<'_>>,
    args: UnifiedSearchArgs,
    states: &ThreadStates,
) -> Result<ContentHits, ContentSearchError<Index::Error>> {
    if states.is_empty() || !args.search_indices.contains(&OpenSearchEntityType::Emails) {
        let (hits, cursor) = index
            .search_unified(args)
            .await
            .map_err(ContentSearchError::Index)?;
        return Ok(ContentHits {
            hits,
            cursor,
            email_states_checked: false,
        });
    }

    let (content, rounds) = read_until_page_kept(
        args,
        |args| async move {
            index
                .search_unified(args)
                .await
                .map_err(ContentSearchError::Index)
        },
        |thread_ids| async move {
            email_search
                .matching_threads(user_id, &thread_ids, states)
                .await
                .map_err(ContentSearchError::ThreadStates)
        },
    )
    .await?;

    let span = tracing::Span::current();
    span.record("search.email_state_rounds", rounds.rounds);
    span.record("search.email_state_threads_checked", rounds.threads_checked);
    span.record("search.email_state_threads_kept", rounds.threads_kept);
    span.record("search.email_state_bound_reached", rounds.bound_reached);
    Ok(content)
}
