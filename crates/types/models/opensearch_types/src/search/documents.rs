//! Document search arguments.

use chrono::{DateTime, Utc};

/// Fewest terms a query needs before [`DocumentTermMatching::Dynamic`]
/// relaxes it. Shorter queries stay a strict AND.
pub const MIN_TERMS_FOR_DYNAMIC_MATCHING: usize = 3;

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
