use std::collections::HashMap;

use crate::{
    Result, delegate_methods,
    search::{
        builder::{SearchQueryBuilder, SearchQueryConfig},
        model::{
            Highlight, SearchGotoCallRecord, SearchGotoContent, SearchHit, parse_highlight_hit,
        },
        properties::build_tag_filter,
        query::{Keys, child_content_query},
        utils::{INNER_HITS_PER_RESULT, millis_to_datetime, split_inner_hits_budget},
    },
};

use models_opensearch::{OpenSearchEntityType, SearchEntityType};
use opensearch_query_builder::{
    BoolQueryBuilder, HasChildQuery, InnerHits, QueryType, ToOpenSearchJson,
};

/// Relation names for the join field. Kept in sync with the upsert path
/// in `upsert::call_record`.
const PARENT_RELATION: &str = "call";
const CHILD_RELATION: &str = "segment";

/// The segment `_source` fields a `SearchHit` carries. Inner hits do not
/// inherit the request-level `_source` filter, so without this every segment
/// comes back with its full `content`, which only the highlight needs.
const SEGMENT_SOURCE_FIELDS: [&str; 5] = [
    "transcript_id",
    "speaker_id",
    "sequence_num",
    "started_at_millis",
    "ended_at_millis",
];

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct CallRecordIndex {
    pub entity_id: uuid::Uuid,
    pub channel_id: Option<uuid::Uuid>,
    #[serde(default)]
    pub participant_ids: Vec<String>,
    #[serde(default)]
    pub channel_name: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub started_at_millis: Option<i64>,
    #[serde(default)]
    pub ended_at_millis: Option<i64>,
}

pub(crate) struct CallRecordSearchConfig;

impl SearchQueryConfig for CallRecordSearchConfig {
    const TITLE_KEY: &'static str = "name";
    const ENTITY_INDEX: OpenSearchEntityType = OpenSearchEntityType::CallRecords;
}

/// Which fields a call search matches on. `Content` (the default) preserves
/// the segment-only `has_child` behavior. `Name` matches the parent `name`.
/// `NameContent` matches either. Mirrors `DocumentSearchMode`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CallRecordSearchMode {
    /// Match terms against the parent `name` only.
    Name,
    /// Match terms against segment `content` only.
    #[default]
    Content,
    /// Match terms against either the parent `name` or segment `content`.
    NameContent,
}

pub(crate) struct CallRecordQueryBuilder {
    inner: SearchQueryBuilder<CallRecordSearchConfig>,
    channel_ids: Vec<String>,
    speaker_ids: Vec<String>,
    excluded_speaker_ids: Vec<String>,
    tag_groups: Vec<Vec<String>>,
    mode: CallRecordSearchMode,
}

impl CallRecordQueryBuilder {
    pub fn new(terms: Vec<String>) -> Self {
        Self {
            inner: SearchQueryBuilder::new(terms),
            channel_ids: Vec::new(),
            speaker_ids: Vec::new(),
            excluded_speaker_ids: Vec::new(),
            tag_groups: Vec::new(),
            mode: CallRecordSearchMode::default(),
        }
    }

    delegate_methods! {
        fn match_type(match_type: &str) -> Self;
        fn page(page: u32) -> Self;
        fn page_size(page_size: u32) -> Self;
        fn user_id(user_id: &str) -> Self;
        fn collapse(collapse: bool) -> Self;
        fn ids(ids: Vec<String>) -> Self;
        fn ids_only(ids_only: bool) -> Self;
        fn excluded_terms(excluded_terms: Vec<String>) -> Self;
    }

    pub fn channel_ids(mut self, channel_ids: Vec<String>) -> Self {
        self.channel_ids = channel_ids;
        self
    }

    pub fn speaker_ids(mut self, speaker_ids: Vec<String>) -> Self {
        self.speaker_ids = speaker_ids;
        self
    }

    /// Leaves out the segments these people said: a call matches only by
    /// what someone else said.
    pub fn excluded_speaker_ids(mut self, excluded_speaker_ids: Vec<String>) -> Self {
        self.excluded_speaker_ids = excluded_speaker_ids;
        self
    }

    /// Tag groups every hit must meet, each by any one of its option ids.
    pub fn tag_groups(mut self, tag_groups: Vec<Vec<String>>) -> Self {
        self.tag_groups = tag_groups;
        self
    }

    pub fn mode(mut self, mode: CallRecordSearchMode) -> Self {
        self.mode = mode;
        self
    }

    /// Parent/child join query. channel_id lives on the parent so it sits on
    /// `bool.filter` directly; speaker_id is child-side so it's a has_child
    /// filter clause. The match clause depends on [`CallRecordSearchMode`]:
    /// the parent `name` (Name), segment `content` via has_child (Content),
    /// or either (NameContent) — mirroring documents.
    pub fn build_bool_query<'a>(&'a self) -> Result<BoolQueryBuilder<'a>> {
        if self.inner.ids_only && self.inner.ids.is_empty() {
            return Err(crate::error::OpensearchClientError::EmptyIdsWithIdsOnly(
                CallRecordSearchConfig::ENTITY_INDEX,
            ));
        }
        // With no word, speakers list the calls they spoke in, as senders
        // list their channel messages, and speakers left out the calls
        // someone else spoke in.
        let speakers_alone = self.inner.terms.is_empty() && self.names_speakers();
        if self.inner.terms.is_empty() && !speakers_alone {
            return Err(crate::error::OpensearchClientError::NoTermsProvided);
        }

        let mut bool_query = BoolQueryBuilder::new();

        // Restrict to parent calls in the call_records alias.
        bool_query.filter(QueryType::term(
            "_index",
            CallRecordSearchConfig::ENTITY_INDEX
                .index_name()
                .to_string(),
        ));
        bool_query.filter(QueryType::term(
            "call_relation",
            PARENT_RELATION.to_string(),
        ));

        // Access is via accessible call ids only — no user_id field.
        if self.inner.ids_only {
            bool_query.filter(QueryType::terms("entity_id", self.inner.ids.clone()));
        } else if !self.inner.ids.is_empty() {
            // ids list narrows even when not ids_only.
            bool_query.filter(QueryType::terms("entity_id", self.inner.ids.clone()));
        }

        // channel_id is denormalized onto the parent in v2.
        if !self.channel_ids.is_empty() {
            bool_query.filter(QueryType::terms("channel_id", self.channel_ids.clone()));
        }

        // Tag filter: a single nested clause matching any of the option ids in
        // the parent's `properties.values`, with no definition_id constraint.
        if let Some(nested) = build_tag_filter(&self.tag_groups) {
            bool_query.filter(nested);
        }

        // Match clause(s) per mode.
        let include_name = matches!(
            self.mode,
            CallRecordSearchMode::Name | CallRecordSearchMode::NameContent
        );
        let include_content = matches!(
            self.mode,
            CallRecordSearchMode::Content | CallRecordSearchMode::NameContent
        );

        if speakers_alone {
            bool_query.must(self.speakers_alone_clause());
        } else if include_name && include_content {
            // A call matches when its name matches every term, or every term
            // matches some segment's content.
            let mut content_bool = BoolQueryBuilder::new();
            for clause in self.build_content_has_child_clauses() {
                content_bool.must(clause);
            }
            let mut matched = BoolQueryBuilder::new();
            matched.minimum_should_match(1);
            matched.should(content_bool.build().into());
            matched.should(self.inner.build_title_term_query()?);
            bool_query.must(matched.build().into());
        } else if include_name {
            bool_query.must(self.inner.build_title_term_query()?);
        } else {
            for clause in self.build_content_has_child_clauses() {
                bool_query.must(clause);
            }
        }

        // A term a minus left out drops every call it would match: by its
        // name, a segment, or either, as the mode reads.
        if include_name {
            for query in self
                .inner
                .excluded_field_queries(CallRecordSearchConfig::TITLE_KEY)?
            {
                bool_query.must_not(query);
            }
        }
        if include_content {
            for term in &self.inner.excluded_terms {
                let has_child = HasChildQuery::new(CHILD_RELATION, self.segment_query(term));
                bool_query.must_not(has_child.into());
            }
        }

        Ok(bool_query)
    }

    /// Whether the search names who spoke, to require or to leave out.
    fn names_speakers(&self) -> bool {
        !(self.speaker_ids.is_empty() && self.excluded_speaker_ids.is_empty())
    }

    /// A segment said by one of the requested speakers, when any are, and
    /// by none of those left out.
    fn speaker_filter<'a>(&'a self, segment: &mut BoolQueryBuilder<'a>) {
        if !self.speaker_ids.is_empty() {
            segment.must(QueryType::terms("speaker_id", self.speaker_ids.clone()));
        }
        if !self.excluded_speaker_ids.is_empty() {
            segment.must_not(QueryType::terms(
                "speaker_id",
                self.excluded_speaker_ids.clone(),
            ));
        }
    }

    /// The calls one of the requested speakers spoke in, or anyone but those
    /// left out, bounded as a word's clause is: within the caller's calls,
    /// with the first [`INNER_HITS_PER_RESULT`] of their segments each, in
    /// the order spoken, whose text comes from the segment's start since no
    /// word matched it.
    fn speakers_alone_clause<'a>(&'a self) -> QueryType<'a> {
        let spoken: QueryType = if self.excluded_speaker_ids.is_empty() {
            QueryType::terms("speaker_id", self.speaker_ids.clone())
        } else {
            let mut spoken = BoolQueryBuilder::new();
            self.speaker_filter(&mut spoken);
            spoken.build().into()
        };
        let inner_hits = InnerHits::new()
            .name("speakers")
            .size(INNER_HITS_PER_RESULT)
            .source_fields(SEGMENT_SOURCE_FIELDS)
            .sort(serde_json::json!([
                { "sequence_num": { "order": "asc", "unmapped_type": "long" } }
            ]))
            .highlight(serde_json::json!({
                "max_analyzer_offset": super::HIGHLIGHT_MAX_ANALYZER_OFFSET,
                "pre_tags": ["<macro_em>"],
                "post_tags": ["</macro_em>"],
                "fields": {
                    "content": {
                        "type": "plain",
                        "number_of_fragments": 1,
                        "no_match_size": super::SENDERS_ALONE_CONTENT_CHARS,
                    }
                }
            }));
        HasChildQuery::new(CHILD_RELATION, spoken)
            .inner_hits(inner_hits)
            .into()
    }

    /// A segment matching `term`, spoken by one of the requested speakers
    /// when any are, and by none of those left out.
    fn segment_query<'a>(&'a self, term: &str) -> QueryType<'a> {
        let term_query = child_content_query(term, &self.inner.match_type);
        if !self.names_speakers() {
            return term_query;
        }
        let mut combined = BoolQueryBuilder::new();
        combined.must(term_query);
        self.speaker_filter(&mut combined);
        combined.build().into()
    }

    /// One `has_child` clause per term. The clauses split
    /// `INNER_HITS_PER_RESULT` between their `inner_hits`, which bring
    /// segment-level highlights back alongside the parent, so a call returns
    /// at most that many segments however many terms the query has. The shared
    /// highlight_query tags every search term on a returned segment regardless
    /// of which clause produced it.
    ///
    /// speaker_id is a child-side field — it lives inside each has_child clause
    /// alongside the term query so the same segment that matches the term must
    /// also be from one of the requested speakers. Filtering speaker_id at the
    /// bool level instead would only require *some* segment in the call to have
    /// the speaker, not necessarily the segment matching the term.
    fn build_content_has_child_clauses<'a>(&'a self) -> Vec<QueryType<'a>> {
        let highlight_query =
            build_all_terms_highlight_query(&self.inner.terms, &self.inner.match_type);
        let budget = split_inner_hits_budget(self.inner.terms.len());

        self.inner
            .terms
            .iter()
            .enumerate()
            .map(|(idx, term)| {
                let has_child = HasChildQuery::new(CHILD_RELATION, self.segment_query(term));
                let Some(size) = budget.size_for_clause(idx) else {
                    return has_child.into();
                };

                let inner_hits = InnerHits::new()
                    .name(format!("term_{idx}"))
                    .size(size)
                    .source_fields(SEGMENT_SOURCE_FIELDS)
                    .highlight(inner_hits_content_highlight(&highlight_query));
                has_child.inner_hits(inner_hits).into()
            })
            .collect()
    }
}

/// Highlight config attached to each `has_child` inner_hits block.
fn inner_hits_content_highlight(highlight_query: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "require_field_match": true,
        "max_analyzer_offset": super::HIGHLIGHT_MAX_ANALYZER_OFFSET,
        "pre_tags": ["<macro_em>"],
        "post_tags": ["</macro_em>"],
        "fields": {
            "content": {
                "type": "plain",
                "number_of_fragments": 1,
                "fragment_size": 1000,
                "highlight_query": highlight_query,
            }
        }
    })
}

fn build_all_terms_highlight_query(terms: &[String], match_type: &str) -> serde_json::Value {
    let term_queries: Vec<serde_json::Value> = terms
        .iter()
        .map(|t| child_content_query(t, match_type).to_json())
        .collect();
    if term_queries.len() == 1 {
        return term_queries.into_iter().next().unwrap();
    }
    serde_json::json!({
        "bool": {
            "should": term_queries,
            "minimum_should_match": 1,
        }
    })
}

#[derive(Debug, Default)]
pub struct CallRecordSearchArgs {
    pub terms: Vec<String>,
    pub user_id: String,
    pub call_ids: Vec<String>,
    pub channel_ids: Vec<String>,
    pub speaker_ids: Vec<String>,
    /// Speakers whose segments are left out.
    pub excluded_speaker_ids: Vec<String>,
    pub page: u32,
    pub page_size: u32,
    pub match_type: String,
    pub collapse: bool,
    pub ids_only: bool,
    pub tag_groups: Vec<Vec<String>>,
    pub mode: CallRecordSearchMode,
}

impl From<CallRecordSearchArgs> for CallRecordQueryBuilder {
    fn from(args: CallRecordSearchArgs) -> Self {
        CallRecordQueryBuilder::new(args.terms)
            .match_type(&args.match_type)
            .page_size(args.page_size)
            .page(args.page)
            .user_id(&args.user_id)
            .ids(args.call_ids)
            .channel_ids(args.channel_ids)
            .speaker_ids(args.speaker_ids)
            .excluded_speaker_ids(args.excluded_speaker_ids)
            .collapse(args.collapse)
            .ids_only(args.ids_only)
            .tag_groups(args.tag_groups)
            .mode(args.mode)
    }
}

// ---------------------------------------------------------------------------
// inner_hits → segment-level SearchHits
// ---------------------------------------------------------------------------

#[derive(Debug, serde::Deserialize)]
struct SegmentInnerHit {
    #[serde(rename = "_id")]
    id: String,
    #[serde(rename = "_score")]
    score: Option<f64>,
    #[serde(rename = "_source")]
    source: SegmentSource,
    #[serde(default)]
    highlight: Option<HashMap<String, Vec<String>>>,
}

#[derive(Debug, serde::Deserialize)]
struct SegmentSource {
    transcript_id: uuid::Uuid,
    #[serde(default)]
    speaker_id: Option<String>,
    #[serde(default)]
    sequence_num: Option<i32>,
    #[serde(default)]
    started_at_millis: Option<i64>,
    #[serde(default)]
    ended_at_millis: Option<i64>,
}

#[derive(Debug, serde::Deserialize)]
struct InnerHitsGroup {
    #[serde(default)]
    hits: InnerHitsList,
}

#[derive(Debug, Default, serde::Deserialize)]
struct InnerHitsList {
    #[serde(default)]
    hits: Vec<SegmentInnerHit>,
}

/// Walk the `inner_hits` block from a join-shape parent hit and emit
/// one `SearchHit` per matching child segment, carrying that segment's
/// `transcript_id`, `speaker_id`, `sequence_num`, timestamps, and
/// highlight — plus the parent's `channel_id` and `participant_ids`
/// threaded through for goto-navigation.
pub(crate) fn expand_inner_hits_to_search_hits(
    parent: &CallRecordIndex,
    inner_hits: &serde_json::Value,
) -> Vec<SearchHit> {
    let groups: HashMap<String, InnerHitsGroup> = match serde_json::from_value(inner_hits.clone()) {
        Ok(g) => g,
        Err(_) => return Vec::new(),
    };

    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut out: Vec<SearchHit> = Vec::new();
    for group in groups.into_values() {
        for seg in group.hits.hits {
            if !seen.insert(seg.id) {
                continue;
            }
            let highlight: Highlight = seg
                .highlight
                .map(|h| {
                    parse_highlight_hit(
                        h,
                        Keys {
                            title_key: CallRecordSearchConfig::TITLE_KEY,
                            content_key: CallRecordSearchConfig::CONTENT_KEY,
                        },
                    )
                })
                .unwrap_or_default();
            out.push(SearchHit {
                entity_id: parent.entity_id,
                entity_type: SearchEntityType::CallRecords,
                score: seg.score,
                highlight,
                goto: Some(SearchGotoContent::CallRecords(SearchGotoCallRecord {
                    channel_id: parent.channel_id,
                    transcript_id: seg.source.transcript_id,
                    speaker_id: seg.source.speaker_id.unwrap_or_default(),
                    sequence_num: seg.source.sequence_num.unwrap_or_default(),
                    started_at: millis_to_datetime(seg.source.started_at_millis)
                        .unwrap_or_default(),
                    ended_at: millis_to_datetime(seg.source.ended_at_millis),
                    participant_ids: parent.participant_ids.clone(),
                })),
                updated_at: millis_to_datetime(parent.started_at_millis),
            });
        }
    }
    out
}

#[cfg(test)]
mod test;
