//! The page algorithm of a unified search: merging the sources' hits into one
//! page of distinct entities, the cursor each source resumes from, the term
//! caps, and reading content pages until the email hits that pass their thread
//! states fill a page. No I/O: the reads are passed in.

use std::collections::HashSet;

use chrono::{DateTime, Utc};

use opensearch_types::SearchEntityType;
use opensearch_types::search::documents::{PropertyDateRange, PropertyFilterArg};
use opensearch_types::search::model::SearchHit;
use opensearch_types::search::unified::UnifiedSearchArgs;
use search_cursor_types::{
    CursorTermMatching, SearchCursor, SearchCursorOption, SearchMethodCursor,
};
use uuid::Uuid;

#[cfg(test)]
mod test;

/// The query holds more than [`MAX_SEARCH_TERMS`] terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooManyTerms;

/// Whether calendar events may appear in this search.
///
/// The flag overrides the request, never the reverse. The AI search tools
/// default `entityTypes` to empty — which means every type — so an environment
/// whose calendar index has not been created and backfilled cannot rely on
/// callers opting out.
pub fn calendar_events_searchable(requested: bool, flag_enabled: bool) -> bool {
    requested && flag_enabled
}

/// Identifies the source of a search result for cursor regeneration
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchSource {
    ChatName,
    ChannelName,
    Content,
    CrmCompany,
}

/// Wrapper for SearchHit that tracks its source for cursor regeneration
pub struct TaggedSearchHit {
    pub hit: SearchHit,
    pub source: SearchSource,
}

/// Find the last TaggedSearchHit matching a given source
pub fn find_last_of_source(
    results: &[TaggedSearchHit],
    source: SearchSource,
) -> Option<&TaggedSearchHit> {
    results.iter().rev().find(|h| h.source == source)
}

/// Generate a cursor from a TaggedSearchHit. A hit without a time sorts at 0
/// in its search, so its cursor resumes there.
pub fn cursor_from_tagged(tagged: &TaggedSearchHit) -> SearchMethodCursor {
    SearchMethodCursor::UpdatedAt {
        entity_id: tagged.hit.entity_id,
        updated_at: tagged.hit.updated_at.unwrap_or(DateTime::UNIX_EPOCH),
        hit_id: tagged.hit.hit_id(),
    }
}

/// The sources' hits in one order, newest first (a hit without a time at 0,
/// where its search puts it), cut at the first hit of the first entity past
/// `page_size`.
///
/// The sort is by time alone and stable, so hits of one time keep the order
/// their own search gave them (content by entity id, then message id,
/// ascending; the name searches by id, descending), and the last hit a source
/// has on the page is the last its own order reached, where its cursor
/// resumes. The page budget is entities, not hits: a document's matching
/// chunks share its time and id, so they stay together. The page is a prefix:
/// a later hit of an entity already on it (a channel's or a thread's next
/// message) waits for the next page rather than jump a hit that was cut,
/// which its source's cursor would then pass for good.
pub fn merge_page(sources: Vec<TaggedSearchHit>, page_size: usize) -> Vec<TaggedSearchHit> {
    let mut combined = sources;
    // A missing time ties with time 0, as in the content sort's script, so
    // the stable sort keeps the source's own order between them.
    combined.sort_by_key(|tagged| {
        std::cmp::Reverse(tagged.hit.updated_at.unwrap_or(DateTime::UNIX_EPOCH))
    });
    let mut entities = HashSet::new();
    let mut page = Vec::with_capacity(combined.len());
    for tagged in combined {
        if !entities.contains(&tagged.hit.entity_id) {
            if entities.len() == page_size {
                break;
            }
            entities.insert(tagged.hit.entity_id);
        }
        page.push(tagged);
    }
    page
}

/// Computes the next cursor for a search source based on pagination state.
///
/// `included_count`/`original_count` are measured in hits: the page is a
/// prefix of the merged order ([`merge_page`]), so a source kept every hit or
/// was cut, and one that was cut resumes after the last hit it kept. A
/// document's chunks stay together, so a chunk-heavy source is not cut by
/// its own chunks.
pub fn compute_next_cursor(
    next_cursor_from_search: &SearchCursorOption,
    included_count: usize,
    original_count: usize,
    last_included_hit: Option<&TaggedSearchHit>,
    original_cursor: &SearchCursorOption,
) -> SearchCursorOption {
    // `included_count < original_count` means the cross-source merge dropped some
    // of this source's hits to stay within the page budget — they must be
    // re-surfaced next page even when the sub-search itself reported Done, so the
    // sub-search reporting Done is not on its own enough to end this source.
    let truncated_in_merge = included_count < original_count;

    if !truncated_in_merge && next_cursor_from_search.is_done() {
        SearchCursorOption::Done
    } else if truncated_in_merge || next_cursor_from_search.has_more() {
        if included_count > 0 {
            SearchCursorOption::NotDone(last_included_hit.map(cursor_from_tagged))
        } else {
            original_cursor.clone()
        }
    } else {
        SearchCursorOption::Done
    }
}

/// Where the content source resumes. Email hits that failed the thread state
/// check were read but not kept, so when the merge kept every content hit the
/// next page starts after the last hit read, which can lie past the last hit
/// kept; a page that kept none still moves on.
pub fn next_content_cursor(
    email_states_checked: bool,
    next_cursor_from_search: &SearchCursorOption,
    included_count: usize,
    original_count: usize,
    last_included_hit: Option<&TaggedSearchHit>,
    original_cursor: &SearchCursorOption,
) -> SearchCursorOption {
    if email_states_checked && included_count == original_count {
        next_cursor_from_search.clone()
    } else {
        compute_next_cursor(
            next_cursor_from_search,
            included_count,
            original_count,
            last_included_hit,
            original_cursor,
        )
    }
}

/// Per-request cap on whitespace-delimited search terms. Each term expands
/// into its own `has_child` clause and is embedded in every clause's highlight
/// query, so query-build cost is quadratic in the term count across the
/// join-shape indices — an unbounded paste can OOM the service. It also keeps
/// an email search under the clauses OpenSearch accepts, so it counts the
/// email text conditions the request sends with the ones typed.
pub const MAX_SEARCH_TERMS: usize = 50;

/// Per-term character cap. Body size also scales with summed term length; real
/// tokens fall well under this, so longer ones are truncated rather than
/// rejected.
pub const MAX_TERM_CHARS: usize = 80;

/// Enforce [`MAX_SEARCH_TERMS`] and [`MAX_TERM_CHARS`] on tokenized terms
/// before they fan out into per-index OpenSearch queries.
pub fn enforce_term_limits(terms: Vec<String>) -> Result<Vec<String>, TooManyTerms> {
    if terms.len() > MAX_SEARCH_TERMS {
        return Err(TooManyTerms);
    }
    Ok(terms.into_iter().map(truncate_term).collect())
}

/// `term` cut to [`MAX_TERM_CHARS`].
pub fn truncate_term(term: String) -> String {
    match term.char_indices().nth(MAX_TERM_CHARS) {
        Some((byte_idx, _)) => term[..byte_idx].to_string(),
        None => term,
    }
}

/// Convert request property filters into OpenSearch property-filter args.
///
/// `entity_type` is dropped: the indexed `properties` field carries only
/// `definition_id` + `values`, and definition ids are globally unique, so the
/// entity type adds nothing to the query. Select-option UUIDs and entity-ref
/// ids both match against `values`. Filters with no values are skipped.
pub fn to_property_filter_args(filters: &[item_filters::PropertyFilter]) -> Vec<PropertyFilterArg> {
    filters
        .iter()
        .filter_map(|f| {
            let values: Vec<String> = f
                .option_ids
                .iter()
                .chain(f.entity_ids.iter())
                .cloned()
                .collect();
            if values.is_empty() && f.date_range.is_none() && f.has_date.is_none() {
                return None;
            }
            Some(PropertyFilterArg {
                definition_id: f.property_definition_id.clone(),
                status_categories: Vec::new(),
                values,
                date_range: f.date_range.as_ref().map(|range| PropertyDateRange {
                    start: range.start,
                    end: range.end,
                }),
                has_date: f.has_date,
            })
        })
        .collect()
}

/// Most OpenSearch pages one request reads to fill a page whose email hits
/// must meet thread states checked in Postgres. A request that reaches it
/// returns what it kept with a cursor past the last hit it read.
pub const MAX_EMAIL_STATE_ROUNDS: u8 = 5;

/// The content hits of one request and where the next request resumes.
pub struct ContentHits {
    pub hits: Vec<SearchHit>,
    pub cursor: SearchCursorOption,
    /// Email hits were checked against thread states, so `cursor` can lie
    /// past hits that were read and dropped.
    pub email_states_checked: bool,
    /// The hits hold every content hit after this time but not every one at
    /// or before it, as a narrowed sender's window ends there
    /// ([`crate::sender_narrowing`]), or a thread set's
    /// ([`crate::set_windows`]): the merge cuts every source at it, and the
    /// next page starts there.
    pub bound: Option<DateTime<Utc>>,
}

impl ContentHits {
    /// Hits read without a thread state check or a bound.
    pub fn unbounded(hits: Vec<SearchHit>, cursor: SearchCursorOption) -> Self {
        Self {
            hits,
            cursor,
            email_states_checked: false,
            bound: None,
        }
    }
}

/// A hit's time as the sorts read it, in milliseconds: a hit without one at 0.
pub fn hit_millis(hit: &SearchHit) -> i64 {
    hit.updated_at.map_or(0, |at| at.timestamp_millis())
}

/// The cursor a page ending at `bound` hands on: content resumes with every
/// hit at or before it, since no entity id sorts before the nil one.
pub fn bound_cursor(bound: DateTime<Utc>) -> SearchMethodCursor {
    SearchMethodCursor::UpdatedAt {
        entity_id: Uuid::nil(),
        updated_at: bound,
        hit_id: None,
    }
}

/// What [`read_until_page_kept`] read to fill its page.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct StateCheckRounds {
    pub rounds: u8,
    pub threads_checked: usize,
    pub threads_kept: usize,
    /// It stopped at [`MAX_EMAIL_STATE_ROUNDS`] with results left and the
    /// page short.
    pub bound_reached: bool,
}

/// Reads pages from `args.cursor`, keeping every hit but the email hits whose
/// thread `matching` leaves out, until `args.page_size` hits are kept (a page
/// counts hits, one per email message, as an unfiltered page does),
/// the results end, or [`MAX_EMAIL_STATE_ROUNDS`] pages have been read. The
/// cursor returned is the last page's, past every hit read.
pub async fn read_until_page_kept<Search, Page, Matching, Matched, Error>(
    mut args: UnifiedSearchArgs,
    mut search: Search,
    mut matching: Matching,
) -> Result<(ContentHits, StateCheckRounds), Error>
where
    Search: FnMut(UnifiedSearchArgs) -> Page,
    Page: Future<Output = Result<(Vec<SearchHit>, SearchCursorOption), Error>>,
    Matching: FnMut(Vec<Uuid>) -> Matched,
    Matched: Future<Output = Result<HashSet<Uuid>, Error>>,
{
    let page_size = args.page_size as usize;
    let mut kept: Vec<SearchHit> = Vec::new();
    let mut stats = StateCheckRounds::default();
    let cursor = loop {
        stats.rounds += 1;
        let (hits, cursor) = search(args.clone()).await?;
        let thread_ids: Vec<Uuid> = hits
            .iter()
            .filter(|hit| hit.entity_type == SearchEntityType::Emails)
            .map(|hit| hit.entity_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        stats.threads_checked += thread_ids.len();
        let matching = if thread_ids.is_empty() {
            HashSet::new()
        } else {
            matching(thread_ids).await?
        };
        stats.threads_kept += matching.len();
        kept.extend(hits.into_iter().filter(|hit| {
            hit.entity_type != SearchEntityType::Emails || matching.contains(&hit.entity_id)
        }));
        if cursor.is_done() || kept.len() >= page_size || stats.rounds >= MAX_EMAIL_STATE_ROUNDS {
            break cursor;
        }
        args.cursor = cursor;
    };
    stats.bound_reached =
        stats.rounds >= MAX_EMAIL_STATE_ROUNDS && cursor.has_more() && kept.len() < page_size;
    Ok((
        ContentHits {
            hits: kept,
            cursor,
            email_states_checked: true,
            bound: None,
        },
        stats,
    ))
}

/// One name source's page of hits and where it would continue.
pub struct SourcePage {
    pub hits: Vec<SearchHit>,
    pub next: SearchCursorOption,
}

impl SourcePage {
    /// A source that did not run this page.
    pub fn done() -> Self {
        Self {
            hits: Vec::new(),
            next: SearchCursorOption::Done,
        }
    }
}

/// Where each source of a unified search read from on this page.
#[derive(Debug, Clone, Default)]
pub struct PageCursors {
    pub chat_name: SearchCursorOption,
    pub channel_name: SearchCursorOption,
    pub content: SearchCursorOption,
    pub crm_company: SearchCursorOption,
}

impl PageCursors {
    /// The cursors a request resumes from, or fresh ones on its first page.
    pub fn of(cursor: Option<&SearchCursor>) -> Self {
        cursor.map_or_else(Self::default, |cursor| Self {
            chat_name: cursor.chat_name_cursor.clone(),
            channel_name: cursor.channel_name_cursor.clone(),
            content: cursor.content_cursor.clone(),
            crm_company: cursor.crm_company_cursor.clone(),
        })
    }
}

/// The page every source of one unified search returned, before the merge.
pub struct SourcePages {
    pub chat_names: SourcePage,
    pub channel_names: SourcePage,
    pub content: ContentHits,
    pub crm_companies: SourcePage,
}

/// Merge each source's page into one page of `page_size` entities
/// ([`merge_page`]), newest first, and the cursor the next page resumes from, `None` once every
/// source is done. `document_term_matching`, and the moment relative dates
/// were read against (`query_time_millis`), are pinned in that cursor.
pub fn merge_unified_page(
    pages: SourcePages,
    read_from: &PageCursors,
    page_size: u32,
    document_term_matching: Option<CursorTermMatching>,
    query_time_millis: Option<i64>,
) -> (Vec<SearchHit>, Option<String>) {
    let SourcePages {
        chat_names,
        channel_names,
        content,
        crm_companies,
    } = pages;

    // Each source's hit count before its hits join the page: the page is a
    // prefix of the merged order, so a source kept every hit or was cut.
    let chat_name_count = chat_names.hits.len();
    let channel_name_count = channel_names.hits.len();
    let content_count = content.hits.len();
    let crm_count = crm_companies.hits.len();

    // Past a content bound content may still hold hits, so the page ends
    // there for every source: a hit cut there counts as cut by the merge.
    let bound_millis = content.bound.map(|bound| bound.timestamp_millis());
    let before_bound = |hit: &SearchHit| bound_millis.is_none_or(|bound| hit_millis(hit) > bound);
    let content_before_bound = content.hits.iter().filter(|hit| before_bound(hit)).count();

    let mut combined: Vec<TaggedSearchHit> = Vec::new();
    combined.extend(chat_names.hits.into_iter().map(|hit| TaggedSearchHit {
        hit,
        source: SearchSource::ChatName,
    }));
    combined.extend(channel_names.hits.into_iter().map(|hit| TaggedSearchHit {
        hit,
        source: SearchSource::ChannelName,
    }));
    combined.extend(content.hits.into_iter().map(|hit| TaggedSearchHit {
        hit,
        source: SearchSource::Content,
    }));
    combined.extend(crm_companies.hits.into_iter().map(|hit| TaggedSearchHit {
        hit,
        source: SearchSource::CrmCompany,
    }));
    combined.retain(|tagged| before_bound(&tagged.hit));
    let final_tagged = merge_page(combined, page_size as usize);

    let included =
        |source: SearchSource| final_tagged.iter().filter(|h| h.source == source).count();

    let new_chat_cursor = compute_next_cursor(
        &chat_names.next,
        included(SearchSource::ChatName),
        chat_name_count,
        find_last_of_source(&final_tagged, SearchSource::ChatName),
        &read_from.chat_name,
    );
    let new_channel_cursor = compute_next_cursor(
        &channel_names.next,
        included(SearchSource::ChannelName),
        channel_name_count,
        find_last_of_source(&final_tagged, SearchSource::ChannelName),
        &read_from.channel_name,
    );
    let new_content_cursor = match content.bound {
        // Every content hit before the bound made the page: content resumes
        // at the bound, however far its read went.
        Some(bound) if included(SearchSource::Content) == content_before_bound => {
            SearchCursorOption::NotDone(Some(bound_cursor(bound)))
        }
        _ => next_content_cursor(
            content.email_states_checked,
            &content.cursor,
            included(SearchSource::Content),
            content_count,
            find_last_of_source(&final_tagged, SearchSource::Content),
            &read_from.content,
        ),
    };
    let new_crm_cursor = compute_next_cursor(
        &crm_companies.next,
        included(SearchSource::CrmCompany),
        crm_count,
        find_last_of_source(&final_tagged, SearchSource::CrmCompany),
        &read_from.crm_company,
    );

    let has_more = new_chat_cursor.has_more()
        || new_channel_cursor.has_more()
        || new_content_cursor.has_more()
        || new_crm_cursor.has_more();
    let next_cursor = if has_more {
        SearchCursor {
            chat_name_cursor: new_chat_cursor,
            content_cursor: new_content_cursor,
            // Projects ride the OpenSearch content cursor; the field
            // stays only so older cursors still decode.
            project_name_cursor: SearchCursorOption::Done,
            crm_company_cursor: new_crm_cursor,
            channel_name_cursor: new_channel_cursor,
            document_term_matching,
            query_time_millis,
        }
        .encode()
    } else {
        None
    };

    (
        final_tagged.into_iter().map(|tagged| tagged.hit).collect(),
        next_cursor,
    )
}
