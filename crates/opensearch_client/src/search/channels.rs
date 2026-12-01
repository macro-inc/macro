pub use crate::search::builder::ChannelSortMode;

use crate::{
    Result, delegate_methods,
    error::{OpensearchClientError, OpensearchOperation, ResponseExt, error_chain},
    search::{
        builder::{SearchQueryBuilder, SearchQueryConfig, thread_sort, updated_at_sort},
        model::{
            DefaultSearchResponse, Hit, MacroEm, SearchGotoChannel, SearchGotoContent, SearchHit,
            exclude_source_content, inject_fragment_size, parse_highlight_hit,
        },
        query::{Keys, TermCombine},
        utils::{millis_between_query, millis_to_datetime},
    },
};

use chrono::DateTime;
use models_opensearch::{OpenSearchEntityType, SearchEntityType, SearchIndex};
use models_search_cursor::{SearchCursorOption, SearchMethodCursor};
use opensearch_query_builder::*;

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct ChannelMessageIndex {
    pub entity_id: uuid::Uuid,
    pub channel_type: String,
    pub org_id: Option<i64>,
    pub message_id: uuid::Uuid,
    /// Threadless messages are indexed with `thread_id == message_id`.
    pub thread_id: uuid::Uuid,
    pub sender_id: String,
    pub mentions: Vec<String>,
    #[serde(default)]
    pub created_at_millis: Option<i64>,
    #[serde(default)]
    pub updated_at_millis: Option<i64>,
}

/// The channel index field of when a message was sent, in epoch
/// milliseconds, stored as doc values only.
const CREATED_AT_MILLIS_FIELD: &str = "created_at_millis";

/// The mention prefix of a user in the index's `mentions` field
/// (`user:<macro user id>`).
const USER_MENTION_PREFIX: &str = "user:";

/// The channel index field of a message's link URLs.
pub(crate) const LINKS_KEY: &str = "links";

#[derive(Default)]
pub(crate) struct ChannelMessageSearchConfig;

impl SearchQueryConfig for ChannelMessageSearchConfig {
    const USER_ID_KEY: Option<&'static str> = Some("sender_id");
    const TITLE_KEY: &'static str = "name";
    // Search authors directly: copying them into content hides body highlights
    // in OpenSearch, including messages with no imported author.
    const CONTENT_FIELDS: &'static [&'static str] = &["content", "imported_author"];
    const LINK_FIELD: Option<&'static str> = Some(LINKS_KEY);
    const ENTITY_INDEX: OpenSearchEntityType = OpenSearchEntityType::Channels;
}

#[derive(Default)]
pub(crate) struct ChannelMessageQueryBuilder {
    inner: SearchQueryBuilder<ChannelMessageSearchConfig>,
    /// No words to match: only the filters choose messages.
    no_terms: bool,
    thread_ids: Vec<String>,
    mentions: Vec<String>,
    sender_ids: Vec<String>,
    excluded_sender_ids: Vec<String>,
    channel_types: Vec<String>,
    created_after_millis: Option<i64>,
    created_before_millis: Option<i64>,
}

impl ChannelMessageQueryBuilder {
    pub fn new(terms: Vec<String>) -> Self {
        Self {
            no_terms: terms.is_empty(),
            // Channel messages are single-doc-per-message, so every term
            // must match the same document.
            inner: SearchQueryBuilder::new(terms).term_combine(TermCombine::And),
            ..Default::default()
        }
    }

    pub fn thread_ids(mut self, thread_ids: Vec<String>) -> Self {
        self.thread_ids = thread_ids;
        self
    }

    pub fn mentions(mut self, mentions: Vec<String>) -> Self {
        self.mentions = mentions;
        self
    }

    pub fn sender_ids(mut self, sender_ids: Vec<String>) -> Self {
        self.sender_ids = sender_ids;
        self
    }

    /// Leaves out the messages these people sent.
    pub fn excluded_sender_ids(mut self, excluded_sender_ids: Vec<String>) -> Self {
        self.excluded_sender_ids = excluded_sender_ids;
        self
    }

    /// Only messages in channels of these types (`public`, `private`,
    /// `direct_message`, `team`).
    pub fn channel_types(mut self, channel_types: Vec<String>) -> Self {
        self.channel_types = channel_types;
        self
    }

    /// Only messages sent at or after `after_millis` and before
    /// `before_millis`.
    pub fn created_between(
        mut self,
        after_millis: Option<i64>,
        before_millis: Option<i64>,
    ) -> Self {
        self.created_after_millis = after_millis;
        self.created_before_millis = before_millis;
        self
    }

    /// Whether a filter chooses messages by something besides their words
    /// and channel, so a search with no words lists the messages it admits.
    fn narrows_messages(&self) -> bool {
        !self.sender_ids.is_empty()
            || !self.excluded_sender_ids.is_empty()
            || !self.mentions.is_empty()
            || !self.thread_ids.is_empty()
            || self.created_after_millis.is_some()
            || self.created_before_millis.is_some()
    }

    // Copy function signature from SearchQueryBuilder
    delegate_methods! {
        fn ids(ids: Vec<String>) -> Self;
        fn match_type(match_type: &str) -> Self;
        fn page(page: u32) -> Self;
        fn page_size(page_size: u32) -> Self;
        fn user_id(user_id: &str) -> Self;
        fn ids_only(ids_only: bool) -> Self;
        fn collapse(collapse: bool) -> Self;
        fn excluded_terms(excluded_terms: Vec<String>) -> Self;
    }

    /// Builds the main bool query for the index. A search with no words
    /// lists the messages its sender, mention, thread and date filters admit
    /// within the channels it reads (always an id allowlist); with none of
    /// those it is refused, as a search with no words always was.
    pub fn build_bool_query<'a>(&'a self) -> Result<BoolQueryBuilder<'a>> {
        let mut content_bool_query = if self.no_terms && self.narrows_messages() {
            self.inner.build_access_bool_query()?
        } else {
            self.inner.build_content_bool_query()?
        };

        // CUSTOM ATTRIBUTES SECTION
        if !self.thread_ids.is_empty() {
            content_bool_query.filter(QueryType::terms("thread_id", self.thread_ids.clone()));
        }

        if !self.mentions.is_empty() {
            content_bool_query.filter(QueryType::terms("mentions", self.mentions.clone()));
        }

        if !self.sender_ids.is_empty() {
            content_bool_query.filter(QueryType::terms("sender_id", self.sender_ids.clone()));
        }
        if !self.excluded_sender_ids.is_empty() {
            content_bool_query.must_not(QueryType::terms(
                "sender_id",
                self.excluded_sender_ids.clone(),
            ));
        }

        if !self.channel_types.is_empty() {
            content_bool_query.filter(QueryType::terms("channel_type", self.channel_types.clone()));
        }

        if let Some(created) = millis_between_query(
            CREATED_AT_MILLIS_FIELD,
            self.created_after_millis,
            self.created_before_millis,
        ) {
            content_bool_query.filter(created);
        }

        // A term a minus left out drops every message it would match.
        for query in self.inner.excluded_content_queries()? {
            content_bool_query.must_not(query);
        }
        // END CUSTOM ATTRIBUTES SECTION

        Ok(content_bool_query)
    }
}

#[derive(Debug, Default)]
pub struct ChannelMessageSearchArgs {
    pub terms: Vec<String>,
    pub user_id: String,
    pub channel_ids: Vec<String>,
    pub page: u32,
    pub page_size: u32,
    pub match_type: String,
    pub thread_ids: Vec<String>,
    pub mentions: Vec<String>,
    pub sender_ids: Vec<String>,
    /// Senders whose messages are left out.
    pub excluded_sender_ids: Vec<String>,
    pub channel_types: Vec<String>,
    pub created_after_millis: Option<i64>,
    pub created_before_millis: Option<i64>,
    pub collapse: bool,
    pub ids_only: bool,
}

impl From<ChannelMessageSearchArgs> for ChannelMessageQueryBuilder {
    fn from(args: ChannelMessageSearchArgs) -> Self {
        ChannelMessageQueryBuilder::new(args.terms)
            .match_type(&args.match_type)
            .page_size(args.page_size)
            .page(args.page)
            .user_id(&args.user_id)
            .thread_ids(args.thread_ids)
            .mentions(args.mentions)
            .ids(args.channel_ids)
            .collapse(args.collapse)
            .ids_only(args.ids_only)
            .sender_ids(args.sender_ids)
            .excluded_sender_ids(args.excluded_sender_ids)
            .channel_types(args.channel_types)
            .created_between(args.created_after_millis, args.created_before_millis)
    }
}

/// Args for the dedicated channel content search endpoint.
#[derive(Debug, Default, Clone)]
pub struct ChannelSearchArgs {
    pub user_id: String,
    pub page_size: u32,
    pub match_type: String,
    pub cursor: SearchCursorOption,
    pub terms: Vec<String>,
    pub channel_ids: Vec<String>,
    pub thread_ids: Vec<String>,
    pub mentions: Vec<String>,
    pub sender_ids: Vec<String>,
    pub created_after_millis: Option<i64>,
    pub created_before_millis: Option<i64>,
    pub sort_mode: ChannelSortMode,
}

fn build_channel_search_request(
    args: &ChannelSearchArgs,
) -> Result<opensearch_query_builder::SearchRequest<'static>> {
    let channel_search_args = ChannelMessageSearchArgs {
        terms: args.terms.clone(),
        user_id: args.user_id.clone(),
        page: 0,
        page_size: args.page_size,
        match_type: args.match_type.clone(),
        collapse: false,
        ids_only: true,
        channel_ids: args.channel_ids.clone(),
        thread_ids: args.thread_ids.clone(),
        mentions: args.mentions.clone(),
        sender_ids: args.sender_ids.clone(),
        excluded_sender_ids: Vec::new(),
        channel_types: Vec::new(),
        created_after_millis: args.created_after_millis,
        created_before_millis: args.created_before_millis,
    };

    let query_builder = ChannelMessageQueryBuilder::from(channel_search_args);
    let bool_query = query_builder.build_bool_query()?;
    let query: QueryType = bool_query.build().into();
    let query = query.to_owned();

    let mut request_builder = SearchRequestBuilder::new();
    request_builder.size(args.page_size + 1);
    request_builder.query(query);

    // A cursor from the other order has the wrong number of values for this
    // sort, which OpenSearch refuses: the search starts over instead.
    if let SearchCursorOption::NotDone(Some(cursor)) = &args.cursor
        && matches!(
            (cursor, args.sort_mode),
            (
                SearchMethodCursor::UpdatedAt { .. },
                ChannelSortMode::Message
            ) | (SearchMethodCursor::Thread { .. }, ChannelSortMode::Thread)
        )
    {
        request_builder.set_search_after(cursor.search_after());
    }

    let sort = match args.sort_mode {
        ChannelSortMode::Message => updated_at_sort(),
        ChannelSortMode::Thread => thread_sort(),
    };
    for s in sort {
        request_builder.add_sort(s);
    }

    let em_field = || {
        HighlightField::new()
            .highlight_type("plain")
            .pre_tags(vec![MacroEm::Open.to_string()])
            .post_tags(vec![MacroEm::Close.to_string()])
    };
    // Messages listed by their filters with no word matched no text, so
    // each message's text comes back from its start, as the unified
    // search's listing does.
    let lists_alone = args.terms.is_empty()
        && (!args.sender_ids.is_empty()
            || !args.mentions.is_empty()
            || !args.thread_ids.is_empty()
            || args.created_after_millis.is_some()
            || args.created_before_millis.is_some());
    let content_field = if lists_alone {
        em_field()
            .number_of_fragments(1)
            .no_match_size(super::SENDERS_ALONE_CONTENT_CHARS)
    } else {
        em_field().number_of_fragments(1)
    };
    let highlight = Highlight::new()
        .require_field_match(true)
        .max_analyzer_offset(super::HIGHLIGHT_MAX_ANALYZER_OFFSET)
        .field("content", content_field)
        .field(LINKS_KEY, em_field().number_of_fragments(1));
    request_builder.highlight(highlight);

    Ok(request_builder.build())
}

pub struct ChannelSearchResults {
    pub hits: Vec<SearchHit>,
    pub next_cursor: SearchCursorOption,
    pub total: i64,
}

#[tracing::instrument(skip(client, args))]
pub(crate) async fn search_channel(
    client: &opensearch::OpenSearch,
    args: ChannelSearchArgs,
) -> Result<ChannelSearchResults> {
    let mut search_request = build_channel_search_request(&args)?.to_json();
    inject_fragment_size(&mut search_request, 1000);
    exclude_source_content(&mut search_request);

    let index = SearchIndex::Channels.as_ref();
    let response = client
        .search(opensearch::SearchParts::Index(&[index]))
        .body(search_request)
        .send()
        .await
        .map_client_error(OpensearchOperation::SearchChannel)
        .await?;

    let bytes = response
        .bytes()
        .await
        .map_err(|e| OpensearchClientError::HttpBytesError {
            details: error_chain(&e),
        })?;

    let result: DefaultSearchResponse<ChannelMessageIndex> = serde_json::from_slice(&bytes)
        .map_err(|e| OpensearchClientError::SearchDeserializationFailed {
            details: e.to_string(),
            raw_body: String::from_utf8_lossy(&bytes).to_string(),
        })?;
    result.warn_on_shard_failures(OpensearchOperation::SearchChannel);

    let total = result.hits.total.value;

    let mut hits: Vec<SearchHit> = result
        .hits
        .hits
        .into_iter()
        .map(channel_hit_to_search_hit)
        .collect();

    let has_more = hits.len() > args.page_size as usize;
    if has_more {
        hits.pop();
    }

    let next_cursor = if has_more {
        let last_cursor = hits
            .last()
            .and_then(|last| build_channel_cursor(last, args.sort_mode));
        SearchCursorOption::NotDone(last_cursor)
    } else {
        SearchCursorOption::Done
    };

    Ok(ChannelSearchResults {
        hits,
        next_cursor,
        total,
    })
}

fn channel_hit_to_search_hit(hit: Hit<ChannelMessageIndex>) -> SearchHit {
    let a = hit.source;
    let highlight = hit
        .highlight
        .map(|h| {
            parse_highlight_hit(
                h,
                Keys {
                    title_key: ChannelMessageSearchConfig::TITLE_KEY,
                    content_key: ChannelMessageSearchConfig::CONTENT_KEY,
                },
            )
        })
        .unwrap_or_default();
    SearchHit {
        entity_id: a.entity_id,
        entity_type: SearchEntityType::Channels,
        score: hit.score,
        highlight,
        goto: Some(SearchGotoContent::Channels(SearchGotoChannel {
            channel_message_id: a.message_id,
            thread_id: (a.thread_id != a.message_id).then_some(a.thread_id),
            sender_id: a.sender_id,
            mentioned_user_ids: mentioned_user_ids(a.mentions),
            created_at: millis_to_datetime(a.created_at_millis).unwrap_or_default(),
            updated_at: millis_to_datetime(a.updated_at_millis).unwrap_or_default(),
        })),
        updated_at: millis_to_datetime(a.updated_at_millis),
    }
}

/// The users an indexed message mentions, by Macro user id, in the order it
/// names them, each once. Mentions of anything but a user are left out.
pub(crate) fn mentioned_user_ids(mentions: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    mentions
        .into_iter()
        .filter_map(|mention| {
            mention
                .strip_prefix(USER_MENTION_PREFIX)
                .map(str::to_string)
        })
        .filter(|user_id| seen.insert(user_id.clone()))
        .collect()
}

fn build_channel_cursor(last: &SearchHit, mode: ChannelSortMode) -> Option<SearchMethodCursor> {
    match mode {
        ChannelSortMode::Message => Some(SearchMethodCursor::UpdatedAt {
            entity_id: last.entity_id,
            // A message without a time sorts at 0 (`updated_at_sort`).
            updated_at: last.updated_at.unwrap_or(DateTime::UNIX_EPOCH),
            hit_id: last.hit_id(),
        }),
        ChannelSortMode::Thread => match &last.goto {
            Some(SearchGotoContent::Channels(ch)) => Some(SearchMethodCursor::Thread {
                thread_id: ch.thread_id.unwrap_or(ch.channel_message_id),
                message_id: ch.channel_message_id,
            }),
            _ => None,
        },
    }
}

#[cfg(test)]
mod test;
