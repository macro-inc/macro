use std::collections::{BTreeMap, HashMap};

use crate::{
    Result, delegate_methods,
    search::{
        builder::{SearchQueryBuilder, SearchQueryConfig},
        model::{Highlight, SearchGotoContent, SearchGotoDocument, SearchHit, parse_highlight_hit},
        properties::{PROPERTIES_PATH, build_tag_filter},
        query::{Keys, child_content_query},
        utils::{INNER_HITS_PER_RESULT, split_inner_hits_budget},
    },
};

use chrono::{DateTime, Utc};
use models_opensearch::{OpenSearchEntityType, SearchEntityType};
use opensearch_query_builder::{
    BoolQueryBuilder, HasChildQuery, InnerHits, NestedQuery, QueryType, ToOpenSearchJson,
};

/// Relation names for the join field. Kept in sync with the upsert path
/// in `upsert::document`.
const PARENT_RELATION: &str = "document";
const CHILD_RELATION: &str = "chunk";

/// The chunk `_source` fields a `SearchHit` carries. Inner hits do not inherit
/// the request-level `_source` filter, so without this every chunk comes back
/// with its full `content`, which only the highlight needs.
const CHUNK_SOURCE_FIELDS: [&str; 2] = ["node_id", "raw_content"];

/// Fewest terms a query needs before [`DocumentTermMatching::Dynamic`]
/// relaxes it. Shorter queries stay a strict AND.
pub const MIN_TERMS_FOR_DYNAMIC_MATCHING: usize = 3;

/// Words too common to tell passages apart. A sentence query matches on its
/// other words. This is Lucene's English stop set.
const STOPWORDS: [&str; 33] = [
    "a", "an", "and", "are", "as", "at", "be", "but", "by", "for", "if", "in", "into", "is", "it",
    "no", "not", "of", "on", "or", "such", "that", "the", "their", "then", "there", "these",
    "they", "this", "to", "was", "will", "with",
];

/// Name of the one `inner_hits` block of the passage clause.
const PASSAGE_INNER_HITS_NAME: &str = "passage";

/// Which fields a document search matches against.
///
/// `Content` (the default) preserves the chunk-only `has_child` behavior.
/// `Name` matches the parent `document_name`. `NameContent` matches either.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DocumentSearchMode {
    /// Match terms against the parent `document_name` only.
    Name,
    /// Match terms against child chunk `content` only.
    #[default]
    Content,
    /// Match a document by its name or its content.
    NameContent,
}

/// How a multi-term content search combines its terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DocumentTermMatching {
    /// Every term matches somewhere in the document, each as a prefix.
    #[default]
    All,
    /// Queries of three or more terms match a document when one passage holds
    /// most of the terms that are not stopwords; only the last term is a
    /// prefix. Shorter queries behave as `All`. Neither set contains the
    /// other: a sentence missing a word now matches, while terms scattered
    /// over different chunks, or cut short before the last one, no longer do.
    Dynamic,
}

/// UTC bounds for an indexed DATE property.
#[derive(Debug, Clone, Copy)]
pub struct PropertyDateRange {
    /// Inclusive lower bound, when provided.
    pub start: Option<DateTime<Utc>>,
    /// Exclusive upper bound, when provided.
    pub end: Option<DateTime<Utc>>,
}

/// A property-equality filter applied against the indexed `properties` nested
/// field. Matches parents that have a nested entry whose `definition_id`
/// equals `definition_id` and whose `values` contains any of `values`.
/// Empty `values` imposes no membership constraint; date predicates still apply.
#[derive(Debug, Clone)]
pub struct PropertyFilterArg {
    /// The property definition id to match on.
    pub definition_id: String,
    /// Candidate values (OR'd). Select-option UUIDs and entity-ref ids both
    /// live in the indexed `values` keyword array.
    pub values: Vec<String>,
    /// UTC range with optional inclusive start and exclusive end.
    pub date_range: Option<PropertyDateRange>,
    /// True for a non-null DATE; false for absent, null, or cleared values.
    pub has_date: Option<bool>,
}

/// Task-only status conditions; inclusions within one condition are alternatives.
#[derive(Debug, Default, Clone)]
pub struct TaskStatusFilterArg {
    /// Semantic categories included by this condition.
    pub include_categories: Vec<String>,
    /// Exact status options included by this condition.
    pub include_options: Vec<String>,
    /// Categories excluded unless explicitly included.
    pub exclude_categories: Vec<String>,
    /// Exact options excluded unless explicitly included.
    pub exclude_options: Vec<String>,
}

impl TaskStatusFilterArg {
    /// Whether this condition imposes no status restriction.
    pub fn is_empty(&self) -> bool {
        self.include_categories.is_empty()
            && self.include_options.is_empty()
            && self.exclude_categories.is_empty()
            && self.exclude_options.is_empty()
    }
}

#[derive(Clone)]
pub(crate) struct DocumentSearchConfig;

/// Parent field holding who owns the document.
const OWNER_KEY: &str = "owner_id";

impl SearchQueryConfig for DocumentSearchConfig {
    const USER_ID_KEY: Option<&'static str> = Some(OWNER_KEY);
    const TITLE_KEY: &'static str = "document_name";
    const ENTITY_INDEX: OpenSearchEntityType = OpenSearchEntityType::Documents;
}

pub(crate) struct DocumentQueryBuilder {
    inner: SearchQueryBuilder<DocumentSearchConfig>,
    sub_types: Vec<String>,
    excluded_sub_types: Vec<String>,
    mode: DocumentSearchMode,
    property_filters: Vec<PropertyFilterArg>,
    task_status_filters: Vec<TaskStatusFilterArg>,
    excluded_property_filters: Vec<PropertyFilterArg>,
    excluded_owner_ids: Vec<String>,
    tag_groups: Vec<Vec<String>>,
    term_matching: DocumentTermMatching,
}

impl DocumentQueryBuilder {
    pub fn new(terms: Vec<String>) -> Self {
        Self {
            inner: SearchQueryBuilder::new(terms),
            sub_types: Vec::new(),
            excluded_sub_types: Vec::new(),
            mode: DocumentSearchMode::default(),
            property_filters: Vec::new(),
            task_status_filters: Vec::new(),
            excluded_property_filters: Vec::new(),
            excluded_owner_ids: Vec::new(),
            tag_groups: Vec::new(),
            term_matching: DocumentTermMatching::default(),
        }
    }

    pub fn mode(mut self, mode: DocumentSearchMode) -> Self {
        self.mode = mode;
        self
    }

    // Copy function signature from SearchQueryBuilder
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

    pub fn sub_types(mut self, sub_types: Vec<String>) -> Self {
        self.sub_types = sub_types;
        self
    }

    /// Leaves out the documents of these sub types; a document with none
    /// stays.
    pub fn excluded_sub_types(mut self, excluded_sub_types: Vec<String>) -> Self {
        self.excluded_sub_types = excluded_sub_types;
        self
    }

    pub fn property_filters(mut self, property_filters: Vec<PropertyFilterArg>) -> Self {
        self.property_filters = property_filters;
        self
    }

    pub fn task_status_filters(mut self, filters: Vec<TaskStatusFilterArg>) -> Self {
        self.task_status_filters = filters;
        self
    }
    /// Leaves out the documents that meet any of these property filters.
    pub fn excluded_property_filters(
        mut self,
        excluded_property_filters: Vec<PropertyFilterArg>,
    ) -> Self {
        self.excluded_property_filters = excluded_property_filters;
        self
    }

    /// Leaves out the documents these people own.
    pub fn excluded_owner_ids(mut self, excluded_owner_ids: Vec<String>) -> Self {
        self.excluded_owner_ids = excluded_owner_ids;
        self
    }

    /// Tag groups every hit must meet, each by any one of its option ids.
    pub fn tag_groups(mut self, tag_groups: Vec<Vec<String>>) -> Self {
        self.tag_groups = tag_groups;
        self
    }

    pub fn term_matching(mut self, term_matching: DocumentTermMatching) -> Self {
        self.term_matching = term_matching;
        self
    }

    /// Parent/child join query: one `has_child` clause per term, ANDed
    /// inside `bool.must`, or a single passage clause under
    /// [`DocumentTermMatching::Dynamic`]. Parent metadata filters (owner, ids,
    /// sub_type) sit on `bool.filter` directly because they live on
    /// the parent doc.
    pub fn build_bool_query<'a>(&'a self) -> Result<BoolQueryBuilder<'a>> {
        if self.inner.ids_only && self.inner.ids.is_empty() {
            return Err(crate::error::OpensearchClientError::EmptyIdsWithIdsOnly(
                DocumentSearchConfig::ENTITY_INDEX,
            ));
        }
        if self.inner.terms.is_empty() {
            return Err(crate::error::OpensearchClientError::NoTermsProvided);
        }

        let mut bool_query = BoolQueryBuilder::new();

        // Restrict to parent documents in the documents alias.
        bool_query.filter(QueryType::term(
            "_index",
            DocumentSearchConfig::ENTITY_INDEX.index_name().to_string(),
        ));
        bool_query.filter(QueryType::term(
            "document_relation",
            PARENT_RELATION.to_string(),
        ));

        // Access control: filter on parent fields (owner_id and/or entity_id).
        bool_query.filter(self.build_parent_filter()?);

        // Optional sub_type filter (parent field).
        if !self.sub_types.is_empty() {
            bool_query.filter(QueryType::terms("sub_type", self.sub_types.clone()));
        }
        if !self.excluded_sub_types.is_empty() {
            bool_query.must_not(QueryType::terms(
                "sub_type",
                self.excluded_sub_types.clone(),
            ));
        }

        // Property filters: one nested clause per filter, ANDed via bool.filter.
        // Each matches a `properties` entry whose definition_id and value line
        // up within the same nested object. On bool.filter, so they constrain
        // both name and content matches.
        for filter in &self.property_filters {
            if let Some(nested) = build_property_filter(filter) {
                bool_query.filter(nested);
            }
        }
        apply_task_status_filters(
            &mut bool_query,
            &self.task_status_filters,
            &self.property_filters,
        );
        for filter in &self.excluded_property_filters {
            if let Some(nested) = build_property_filter(filter) {
                bool_query.must_not(nested);
            }
        }
        if !self.excluded_owner_ids.is_empty() {
            bool_query.must_not(QueryType::terms(
                OWNER_KEY.to_string(),
                self.excluded_owner_ids.clone(),
            ));
        }

        // Tag filter: nested clause(s) matching `properties.values` with no
        // definition_id constraint. Option ids are globally unique, so this
        // ORs (or ANDs, for match-all) tags across definitions.
        if let Some(nested) = build_tag_filter(&self.tag_groups) {
            bool_query.filter(nested);
        }

        // Match clause(s) per mode: the parent `document_name` (Name), child
        // chunk `content` via has_child (Content), or either (NameContent).
        let include_name = matches!(
            self.mode,
            DocumentSearchMode::Name | DocumentSearchMode::NameContent
        );
        let include_content = matches!(
            self.mode,
            DocumentSearchMode::Content | DocumentSearchMode::NameContent
        );

        if include_name && include_content {
            // A document matches when its name matches every term, or its
            // content matches.
            let mut content_bool = BoolQueryBuilder::new();
            for clause in self.build_content_clauses() {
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
            for clause in self.build_content_clauses() {
                bool_query.must(clause);
            }
        }

        // A term a minus left out drops every document it would match: by
        // its name, a chunk of its content, or either, as the mode reads.
        if include_name {
            for query in self
                .inner
                .excluded_field_queries(DocumentSearchConfig::TITLE_KEY)?
            {
                bool_query.must_not(query);
            }
        }
        if include_content {
            for term in &self.inner.excluded_terms {
                let query = child_content_query(term, &self.inner.match_type);
                bool_query.must_not(HasChildQuery::new(CHILD_RELATION, query).into());
            }
        }

        Ok(bool_query)
    }

    /// The clauses a document's content must all satisfy.
    fn build_content_clauses<'a>(&'a self) -> Vec<QueryType<'a>> {
        match self.build_passage_has_child_clause() {
            Some(passage_clause) => vec![passage_clause],
            None => self.build_content_has_child_clauses(),
        }
    }

    /// One `has_child` clause per term, each carrying its own `inner_hits` so
    /// highlights and chunk-nav data come back alongside the parent. The
    /// clauses split [`INNER_HITS_PER_RESULT`] between them, so a document
    /// returns at most that many chunks however many terms the query has. The
    /// shared `highlight_query` ORs every term so a returned chunk gets tagged
    /// for every term it contains, not just the one its clause matched.
    fn build_content_has_child_clauses<'a>(&'a self) -> Vec<QueryType<'a>> {
        let term_queries: Vec<QueryType<'a>> = self
            .inner
            .terms
            .iter()
            .map(|term| child_content_query(term, &self.inner.match_type))
            .collect();
        let highlight_query = build_any_term_highlight_query(&term_queries);
        let budget = split_inner_hits_budget(term_queries.len());

        term_queries
            .into_iter()
            .enumerate()
            .map(|(idx, inner_query)| {
                let has_child = HasChildQuery::new(CHILD_RELATION, inner_query);
                let Some(size) = budget.size_for_clause(idx) else {
                    return has_child.into();
                };
                let inner_hits = InnerHits::new()
                    .name(format!("term_{idx}"))
                    .size(size)
                    .source_fields(CHUNK_SOURCE_FIELDS)
                    .highlight(inner_hits_content_highlight(&highlight_query));
                has_child.inner_hits(inner_hits).into()
            })
            .collect()
    }

    /// The single `has_child` clause of [`DocumentTermMatching::Dynamic`], or
    /// `None` when the query keeps the per-term AND: it has too few terms, or
    /// nothing but stopwords.
    ///
    /// A document matches when one chunk holds enough of the query's terms:
    /// all of them up to two, three quarters (rounded down) beyond that.
    /// Stopwords and repeated terms are left out of the count. Only the last
    /// term expands as a prefix, because it is the one still being typed; the
    /// per-term AND expands every term, which is what makes long queries slow
    /// to match.
    fn build_passage_has_child_clause<'a>(&'a self) -> Option<QueryType<'a>> {
        let terms = &self.inner.terms;
        if self.term_matching != DocumentTermMatching::Dynamic
            || terms.len() < MIN_TERMS_FOR_DYNAMIC_MATCHING
        {
            return None;
        }

        let mut counted_terms: Vec<String> = Vec::new();
        let mut term_queries: Vec<QueryType<'a>> = Vec::new();
        for (idx, term) in terms.iter().enumerate() {
            let is_last_term = idx + 1 == terms.len();
            let match_type = if is_last_term {
                self.inner.match_type.as_str()
            } else {
                "exact"
            };
            let term_query = child_content_query(term, match_type);

            // A last term that expands as a prefix is a word still being
            // typed: `for` may be the start of `forecast`, so it is kept.
            let is_prefix = matches!(
                term_query,
                QueryType::MatchBoolPrefix(_) | QueryType::MatchPhrasePrefix(_)
            );
            let lowercase = term.to_lowercase();
            if counted_terms.contains(&lowercase)
                || (STOPWORDS.contains(&lowercase.as_str()) && !is_prefix)
            {
                continue;
            }
            counted_terms.push(lowercase);
            term_queries.push(term_query);
        }
        if term_queries.is_empty() {
            return None;
        }

        let highlight_query = build_any_term_highlight_query(&term_queries);
        let required = i32::try_from(required_term_count(term_queries.len())).ok()?;
        let mut passage = BoolQueryBuilder::new();
        passage.minimum_should_match(required);
        for term_query in term_queries {
            passage.should(term_query);
        }

        let inner_hits = InnerHits::new()
            .name(PASSAGE_INNER_HITS_NAME)
            .size(INNER_HITS_PER_RESULT)
            .source_fields(CHUNK_SOURCE_FIELDS)
            .highlight(inner_hits_content_highlight(&highlight_query));
        Some(
            HasChildQuery::new(CHILD_RELATION, passage.build().into())
                .inner_hits(inner_hits)
                .into(),
        )
    }

    /// Build the access-control filter using parent-side fields: either
    /// `entity_id ∈ ids` (ids_only), `owner_id` alone, or a should-bool of
    /// both when ids are provided alongside the owner.
    fn build_parent_filter<'a>(&'a self) -> Result<QueryType<'a>> {
        let owner_key =
            DocumentSearchConfig::USER_ID_KEY.expect("documents config has owner_id key");

        if self.inner.ids_only {
            return Ok(QueryType::terms("entity_id", self.inner.ids.clone()));
        }
        let owner_query = QueryType::term(owner_key.to_string(), self.inner.user_id.clone());
        if self.inner.ids.is_empty() {
            return Ok(owner_query);
        }
        let mut filter = BoolQueryBuilder::new();
        filter.minimum_should_match(1);
        filter.should(QueryType::terms("entity_id", self.inner.ids.clone()));
        filter.should(owner_query);
        Ok(filter.build().into())
    }
}

const STATUS_DEFINITION_ID: &str = "00000001-0000-0000-0000-000000000002";

fn status_query<'a>() -> BoolQueryBuilder<'a> {
    let mut query = BoolQueryBuilder::new();
    query.filter(QueryType::term(
        "properties.definition_id",
        STATUS_DEFINITION_ID.to_string(),
    ));
    query
}

fn nested_status<'a>(query: BoolQueryBuilder<'a>) -> QueryType<'a> {
    NestedQuery::new(PROPERTIES_PATH, query.build().into())
        .ignore_unmapped(true)
        .into()
}

fn apply_task_status_filters<'a>(
    query: &mut BoolQueryBuilder<'a>,
    filters: &[TaskStatusFilterArg],
    properties: &[PropertyFilterArg],
) {
    if filters.iter().all(TaskStatusFilterArg::is_empty) {
        return;
    }
    query.filter(QueryType::term("sub_type", "task".to_string()));
    let explicit: Vec<String> = properties
        .iter()
        .filter(|property| property.definition_id == STATUS_DEFINITION_ID)
        .flat_map(|property| property.values.iter().cloned())
        .chain(
            filters
                .iter()
                .flat_map(|filter| filter.include_options.iter().cloned()),
        )
        .collect();
    for filter in filters {
        if !filter.include_categories.is_empty() || !filter.include_options.is_empty() {
            let mut included = status_query();
            included.minimum_should_match(1);
            if !filter.include_categories.is_empty() {
                included.should(QueryType::terms(
                    "properties.status_category",
                    filter.include_categories.clone(),
                ));
            }
            if !filter.include_options.is_empty() {
                included.should(QueryType::terms(
                    "properties.values",
                    filter.include_options.clone(),
                ));
            }
            query.filter(nested_status(included));
        }
        let categories: Vec<String> = filter
            .exclude_categories
            .iter()
            .filter(|category| !filter.include_categories.contains(category))
            .cloned()
            .collect();
        if !categories.is_empty() {
            let mut excluded = status_query();
            excluded.filter(QueryType::terms("properties.status_category", categories));
            if !explicit.is_empty() {
                excluded.must_not(QueryType::terms("properties.values", explicit.clone()));
            }
            query.must_not(nested_status(excluded));
        }
        let options: Vec<String> = filter
            .exclude_options
            .iter()
            .filter(|option| !explicit.contains(option))
            .cloned()
            .collect();
        if !options.is_empty() {
            let mut excluded = status_query();
            excluded.filter(QueryType::terms("properties.values", options));
            query.must_not(nested_status(excluded));
        }
    }
}

/// Build a `nested` query over `properties` for one property filter:
/// a parent matches when it has a nested entry with `definition_id` equal to
/// the filter's id AND `values` containing any of the filter's values.
/// Returns `None` when the filter carries no values.
fn build_property_filter<'a>(filter: &PropertyFilterArg) -> Option<QueryType<'a>> {
    if filter.values.is_empty() && filter.date_range.is_none() && filter.has_date.is_none() {
        return None;
    }
    let definition_field = format!("{PROPERTIES_PATH}.definition_id");
    let date_field = format!("{PROPERTIES_PATH}.date_value");
    let nested = |value_query: QueryType<'a>| {
        let mut inner = BoolQueryBuilder::new();
        inner.filter(QueryType::term(
            definition_field.clone(),
            filter.definition_id.clone(),
        ));
        inner.filter(value_query);
        NestedQuery::new(PROPERTIES_PATH, inner.build().into())
            .ignore_unmapped(true)
            .into()
    };
    if filter.date_range.is_none() && filter.has_date.is_none() {
        return Some(nested(QueryType::terms(
            format!("{PROPERTIES_PATH}.values"),
            filter.values.clone(),
        )));
    }
    let mut outer = BoolQueryBuilder::new();
    if !filter.values.is_empty() {
        outer.filter(nested(QueryType::terms(
            format!("{PROPERTIES_PATH}.values"),
            filter.values.clone(),
        )));
    }
    if let Some(bounds) = filter.date_range {
        let mut range = QueryType::range(date_field.clone());
        if let Some(start) = bounds.start {
            range.gte(start.timestamp_millis());
        }
        if let Some(end) = bounds.end {
            range.lt(end.timestamp_millis());
        }
        outer.filter(nested(range.build().into()));
    }
    match filter.has_date {
        Some(true) => outer.filter(nested(QueryType::Exists(date_field.into()))),
        Some(false) => outer.must_not(nested(QueryType::Exists(date_field.into()))),
        None => &mut outer,
    };
    Some(outer.build().into())
}

/// Highlight config attached to each `has_child` inner_hits block.
/// Matches the top-level documents highlight (plain highlighter,
/// `<macro_em>` tags, single fragment) so chunk hits come back with
/// the same shape downstream consumers already handle.
///
/// `highlight_query` lets each clause tag every search term in the
/// returned chunk content, not just the term its own has_child matched.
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

/// Combined OR-of-all-terms query used as the inner_hits highlight_query.
/// Single-term queries return that one term's query directly; multi-term
/// builds a `bool.should` so the highlighter tags every search term it
/// finds in the chunk's content.
fn build_any_term_highlight_query(term_queries: &[QueryType<'_>]) -> serde_json::Value {
    if let [term_query] = term_queries {
        return term_query.to_json();
    }
    let term_queries: Vec<serde_json::Value> =
        term_queries.iter().map(ToOpenSearchJson::to_json).collect();
    serde_json::json!({
        "bool": {
            "should": term_queries,
            "minimum_should_match": 1,
        }
    })
}

/// How many of `term_count` terms one passage must hold under
/// [`DocumentTermMatching::Dynamic`]: all of them up to two, three quarters
/// (rounded down) beyond that. OpenSearch writes this rule `2<75%`.
fn required_term_count(term_count: usize) -> usize {
    if term_count <= 2 {
        return term_count;
    }
    term_count * 3 / 4
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct DocumentIndex {
    pub entity_id: uuid::Uuid,
    pub document_name: String,
    pub owner_id: String,
    pub file_type: String,
    #[serde(default)]
    pub updated_at_millis: Option<i64>,
}

#[derive(Debug)]
pub struct DocumentSearchArgs {
    pub terms: Vec<String>,
    pub user_id: String,
    pub document_ids: Vec<String>,
    pub page: u32,
    pub page_size: u32,
    pub match_type: String,
    pub collapse: bool,
    pub ids_only: bool,
    pub sub_types: Vec<String>,
    pub excluded_sub_types: Vec<String>,
    pub mode: DocumentSearchMode,
    pub property_filters: Vec<PropertyFilterArg>,
    /// Semantic task status conditions, applied only to tasks.
    pub task_status_filters: Vec<TaskStatusFilterArg>,
    /// Property filters a hit must meet none of.
    pub excluded_property_filters: Vec<PropertyFilterArg>,
    /// Owners whose documents are left out.
    pub excluded_owner_ids: Vec<String>,
    pub tag_groups: Vec<Vec<String>>,
    pub term_matching: DocumentTermMatching,
}

impl From<DocumentSearchArgs> for DocumentQueryBuilder {
    fn from(args: DocumentSearchArgs) -> Self {
        DocumentQueryBuilder::new(args.terms)
            .match_type(&args.match_type)
            .page_size(args.page_size)
            .page(args.page)
            .user_id(&args.user_id)
            .ids(args.document_ids)
            .collapse(args.collapse)
            .ids_only(args.ids_only)
            .sub_types(args.sub_types)
            .excluded_sub_types(args.excluded_sub_types)
            .mode(args.mode)
            .property_filters(args.property_filters)
            .task_status_filters(args.task_status_filters)
            .excluded_property_filters(args.excluded_property_filters)
            .excluded_owner_ids(args.excluded_owner_ids)
            .tag_groups(args.tag_groups)
            .term_matching(args.term_matching)
    }
}

// ---------------------------------------------------------------------------
// inner_hits → chunk-level SearchHits
// ---------------------------------------------------------------------------

/// One child chunk as it appears under `inner_hits.<term_name>.hits.hits[]`.
/// The fields we deserialize are exactly what we need to build a
/// `SearchHit` — anything else OpenSearch sends back is dropped.
#[derive(Debug, serde::Deserialize)]
struct ChunkInnerHit {
    #[serde(rename = "_id")]
    id: String,
    #[serde(rename = "_score")]
    score: Option<f64>,
    #[serde(rename = "_source")]
    source: ChunkSource,
    #[serde(default)]
    highlight: Option<HashMap<String, Vec<String>>>,
}

/// The chunk-only `_source` fields we surface in a `SearchHit.goto`.
#[derive(Debug, serde::Deserialize)]
struct ChunkSource {
    #[serde(default)]
    node_id: String,
    #[serde(default)]
    raw_content: Option<String>,
}

/// The shape of one entry under `inner_hits` — keyed by the
/// `has_child` clause name (e.g. `term_0`).
#[derive(Debug, serde::Deserialize)]
struct InnerHitsGroup {
    #[serde(default)]
    hits: InnerHitsList,
}

#[derive(Debug, Default, serde::Deserialize)]
struct InnerHitsList {
    #[serde(default)]
    hits: Vec<ChunkInnerHit>,
}

/// Walk the `inner_hits` block from a join-shape parent hit and emit
/// one `SearchHit` per matching chunk, carrying that chunk's
/// `node_id`, `raw_content`, score, and highlight.
///
/// A chunk matched by multiple `has_child` clauses (multi-term queries)
/// appears once per term in the response; we dedup by chunk `_id` so a
/// single chunk maps to a single `SearchHit` downstream. Clauses are read in
/// name order, so the same response always yields the same first passage.
///
/// Returns an empty vec if `inner_hits` is malformed or carries no
/// chunks — callers fall back to emitting a single parent hit so the
/// document still surfaces in results.
pub(crate) fn expand_inner_hits_to_search_hits(
    entity_id: uuid::Uuid,
    updated_at: Option<DateTime<Utc>>,
    inner_hits: &serde_json::Value,
) -> Vec<SearchHit> {
    let groups: BTreeMap<String, InnerHitsGroup> = match serde_json::from_value(inner_hits.clone())
    {
        Ok(g) => g,
        Err(_) => return Vec::new(),
    };
    // `term_10` sorts before `term_2` as a string; shorter names first puts
    // the groups back in clause order.
    let mut groups: Vec<(String, InnerHitsGroup)> = groups.into_iter().collect();
    groups.sort_by_key(|(name, _)| name.len());

    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut out: Vec<SearchHit> = Vec::new();
    for (_, group) in groups {
        for chunk in group.hits.hits {
            if !seen.insert(chunk.id) {
                continue;
            }
            let highlight: Highlight = chunk
                .highlight
                .map(|h| {
                    parse_highlight_hit(
                        h,
                        Keys {
                            title_key: DocumentSearchConfig::TITLE_KEY,
                            content_key: DocumentSearchConfig::CONTENT_KEY,
                        },
                    )
                })
                .unwrap_or_default();
            out.push(SearchHit {
                entity_id,
                entity_type: SearchEntityType::Documents,
                score: chunk.score,
                highlight,
                goto: Some(SearchGotoContent::Documents(SearchGotoDocument {
                    node_id: chunk.source.node_id,
                    raw_content: chunk.source.raw_content,
                })),
                updated_at,
            });
        }
    }
    out
}

#[cfg(test)]
mod test;
