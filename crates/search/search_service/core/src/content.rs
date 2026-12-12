//! The content source of a unified search: one OpenSearch query across every
//! content index the search reaches, with email hits checked against the
//! thread states the request asked for, or one sender's mail or one thread
//! set's narrowed to its newest threads.

use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use opensearch_types::OpenSearchEntityType;
use opensearch_types::search::model::SearchHit;
use opensearch_types::search::unified::UnifiedSearchArgs;
use rootcause::Report;
use search_cursor_types::SearchCursorOption;

use crate::email_search::{
    EmailSearchService, EmailSearchSource, SetAllowlist, ThreadStates, set_path_fields,
};
use crate::sender_narrowing::{SenderSearch, read_sender_narrowed, record_sender_rounds};
use crate::set_windows::{
    SetWindowPath, SetWindowSearch, SetWindowed, narrowed_to, read_set_windowed, record_set_windows,
};
use crate::unified_page::{ContentHits, read_until_page_kept};

#[cfg(test)]
mod test;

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
/// on the current span how many pages and threads that took. A search of one
/// `sender`'s mail reads it narrowed to the sender's newest threads (see
/// [`read_sender_narrowed`]), and a search of one thread `set` narrowed to
/// the set's newest threads (see [`read_set_windowed`]), and records how.
pub async fn search_content<Index: ContentIndex, Source: EmailSearchSource>(
    index: &Index,
    email_search: &EmailSearchService<Source>,
    user_id: &MacroUserId<Lowercase<'_>>,
    args: UnifiedSearchArgs,
    states: &ThreadStates,
    sender: Option<&SenderSearch>,
    set: Option<&SetWindowSearch>,
) -> Result<ContentHits, ContentSearchError<Index::Error>> {
    let searches_emails = args.search_indices.contains(&OpenSearchEntityType::Emails);
    if let Some(set) =
        set.filter(|set| searches_emails && *states == ThreadStates::of_set(set.set.set()))
    {
        return search_set_windowed(index, email_search, user_id, args, states, set).await;
    }
    if let Some(sender) = sender.filter(|_| searches_emails && states.is_empty()) {
        let (content, rounds) = read_sender_narrowed(
            args,
            sender,
            |args| async move {
                index
                    .search_unified(args)
                    .await
                    .map_err(ContentSearchError::Index)
            },
            |before, limit| email_search.0.received_from(sender, before, limit),
            |after, before, limit| {
                email_search
                    .0
                    .own_mail_threads(sender, after, before, limit)
            },
        )
        .await?;
        record_sender_rounds(&tracing::Span::current(), &rounds);
        return Ok(content);
    }
    if states.is_empty() || !searches_emails {
        let (hits, cursor) = index
            .search_unified(args)
            .await
            .map_err(ContentSearchError::Index)?;
        return Ok(ContentHits::unbounded(hits, cursor));
    }

    search_page_checked(index, email_search, user_id, args, states).await
}

/// Reads pages from `args.cursor`, keeping only the email hits whose thread
/// meets `states` (see [`read_until_page_kept`]), and records on the current
/// span how many pages and threads that took.
async fn search_page_checked<Index: ContentIndex, Source: EmailSearchSource>(
    index: &Index,
    email_search: &EmailSearchService<Source>,
    user_id: &MacroUserId<Lowercase<'_>>,
    args: UnifiedSearchArgs,
    states: &ThreadStates,
) -> Result<ContentHits, ContentSearchError<Index::Error>> {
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

/// Reads the page of one thread `set`'s mail a window at a time, and when
/// the windows cannot narrow it reads it as before: as an allowlist of every
/// thread of the set in the caller's inboxes when they hold no more than
/// [`crate::email_search::MAX_THREAD_SET_ALLOWLIST`], or checking each page's
/// hits against the set: past the cap, or when a window read failed, without
/// reading the set. `args` and `states` are the page check's.
async fn search_set_windowed<Index: ContentIndex, Source: EmailSearchSource>(
    index: &Index,
    email_search: &EmailSearchService<Source>,
    user_id: &MacroUserId<Lowercase<'_>>,
    args: UnifiedSearchArgs,
    states: &ThreadStates,
    set: &SetWindowSearch,
) -> Result<ContentHits, ContentSearchError<Index::Error>> {
    let (windowed, rounds) = read_set_windowed(
        args,
        set,
        |args| async move {
            index
                .search_unified(args)
                .await
                .map_err(ContentSearchError::Index)
        },
        |before, newer_limit, limit| {
            email_search
                .0
                .set_window(&set.link_ids, set.set, before, newer_limit, limit)
        },
    )
    .await?;
    let span = tracing::Span::current();
    record_set_windows(&span, set.set, &rounds);
    let args = match windowed {
        SetWindowed::Read(content) => return Ok(content),
        SetWindowed::FallBack(args) => *args,
    };
    // Past the cap of the threads every page searches the whole set is past
    // it too, and a window read that failed, mostly past its timeout, says
    // the whole set's read would too.
    if !matches!(
        rounds.path,
        SetWindowPath::OverCap | SetWindowPath::ReadFailed
    ) && let SetAllowlist::Threads(own) = email_search
        .own_set_threads(&set.link_ids, set.set.set())
        .await
    {
        let (_, threads_field) = set_path_fields(set.set.set());
        span.record(threads_field, own.len() + set.shared_in_set.len());
        let Some(args) = narrowed_to(&args, &own, &set.shared_in_set) else {
            return Ok(ContentHits::unbounded(Vec::new(), SearchCursorOption::Done));
        };
        let (hits, cursor) = index
            .search_unified(args)
            .await
            .map_err(ContentSearchError::Index)?;
        return Ok(ContentHits::unbounded(hits, cursor));
    }
    search_page_checked(index, email_search, user_id, args, states).await
}
