//! Viewer-aware channel name search. The [`ChannelNames`] port (Postgres in
//! `channels_outbound::channel_name::PgChannelNames`) finds the channels whose
//! name, as the viewer sees it, matches; the page of hits is then resolved to
//! those names and highlighted.

use channels_core::channel_names::ChannelNamePattern;
use channels_core::models::ChannelType;
use macro_user_id::{
    lowercased::Lowercase,
    user_id::{MacroUserId, MacroUserIdStr},
};
use search_cursor_types::{SearchCursorOption, SearchMethodCursor};
use uuid::Uuid;
use {channels_core::channel_names::ChannelNameSearch, channels_core::channel_names::ChannelNames};

use crate::{
    NameSearchError, NameSearchResult, PaginatedResult, SearchEntityType, escape_like,
    escape_regex, highlight::highlight_name_terms,
};

/// Narrows a channel name search beyond the viewer's own participation.
#[derive(Debug, Default)]
pub struct ChannelNameSearchScope<'a> {
    /// Only these channels; empty means every channel the viewer is in.
    pub channel_ids: &'a [Uuid],
    /// Only these channel types; empty means every type.
    pub channel_types: &'a [ChannelType],
    /// Words and phrases no name may hold: a channel whose name, as the
    /// viewer sees it, matches one as a term would is left out.
    pub excluded_terms: &'a [String],
}

/// Searches the names of channels in which the user is an active participant,
/// as that user sees them: stored names, and for DMs and unnamed private
/// channels the other participants' names. `term` splits on whitespace and
/// commas; every part must match the stored name or some other participant,
/// as a case-insensitive substring, or as a whole word when `exact_match` is
/// set, and no word of `scope.excluded_terms` may match either. A part
/// holding `@` also matches the address of any other member, in every kind
/// of channel: as a substring, or as the whole address when `exact_match` is
/// set. Results are newest `updated_at` first with the matched name
/// highlighted.
#[tracing::instrument(
    skip_all,
    fields(
        channel_types = ?scope.channel_types,
        channel_id_count = scope.channel_ids.len(),
        excluded_term_count = scope.excluded_terms.len(),
        term_len = term.len(),
        exact_match,
        limit,
        result_count = tracing::field::Empty,
        outcome = tracing::field::Empty,
    )
)]
pub async fn search_channel_names<'a>(
    channel_names: &dyn ChannelNames<Err = sqlx::Error>,
    macro_user_id: &MacroUserId<Lowercase<'a>>,
    scope: ChannelNameSearchScope<'_>,
    term: String,
    exact_match: bool,
    limit: u32,
    cursor: Option<SearchMethodCursor>,
) -> Result<PaginatedResult<NameSearchResult>, NameSearchError> {
    let found = find_channel_names(
        channel_names,
        macro_user_id,
        scope,
        term,
        exact_match,
        limit,
        cursor,
    )
    .await;
    crate::record_search_outcome(&found);
    found
}

async fn find_channel_names<'a>(
    channel_names: &dyn ChannelNames<Err = sqlx::Error>,
    macro_user_id: &MacroUserId<Lowercase<'a>>,
    scope: ChannelNameSearchScope<'_>,
    term: String,
    exact_match: bool,
    limit: u32,
    cursor: Option<SearchMethodCursor>,
) -> Result<PaginatedResult<NameSearchResult>, NameSearchError> {
    let terms: Vec<&str> = term
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|part| !part.is_empty())
        .collect();
    if terms.is_empty() {
        return Err(NameSearchError::EmptySearchTerm);
    }
    let after = match cursor {
        None => None,
        Some(cursor) => {
            let (entity_id, updated_at) = cursor
                .as_updated_at()
                .ok_or(NameSearchError::IncompatibleCursor)?;
            Some((updated_at, entity_id))
        }
    };
    let pattern = |part: &str| ChannelNamePattern {
        name: if exact_match {
            format!(r"(^|\W){}($|\W)", escape_regex(part))
        } else {
            format!("%{}%", escape_like(part))
        },
        member_address: part.contains('@').then(|| {
            if exact_match {
                format!("^{}$", escape_regex(part))
            } else {
                format!("%{}%", escape_like(part))
            }
        }),
    };
    let patterns: Vec<ChannelNamePattern> = terms.iter().map(|part| pattern(part)).collect();
    let excluded_patterns: Vec<ChannelNamePattern> = scope
        .excluded_terms
        .iter()
        .map(|excluded| pattern(excluded))
        .collect();
    let viewer_user_id = MacroUserIdStr(macro_user_id.clone());

    let matches = channel_names
        .match_channel_names(ChannelNameSearch {
            viewer_user_id: viewer_user_id.clone(),
            patterns: &patterns,
            excluded_patterns: &excluded_patterns,
            regex_patterns: exact_match,
            outside_members: true,
            channel_ids: scope.channel_ids,
            channel_types: scope.channel_types,
            after,
            limit: i64::from(limit) + 1,
        })
        .await
        .map_err(crate::database_error)?;
    let channel_ids: Vec<Uuid> = matches.iter().map(|hit| hit.channel_id).collect();
    let mut names = channel_names
        .batch_resolve_channel_names(&channel_ids, viewer_user_id)
        .await?;

    let results: Vec<NameSearchResult> = matches
        .into_iter()
        .filter_map(|hit| {
            let name = names.remove(&hit.channel_id)?;
            let highlighted = highlight_name_terms(&name, &terms);
            Some(NameSearchResult {
                entity_id: hit.channel_id,
                entity_type: SearchEntityType::Channels,
                name: highlighted.unwrap_or(name),
                updated_at: hit.updated_at,
            })
        })
        .collect();
    tracing::Span::current().record("result_count", results.len());

    Ok(SearchCursorOption::paginate(results, limit as usize))
}

#[cfg(test)]
mod test;
