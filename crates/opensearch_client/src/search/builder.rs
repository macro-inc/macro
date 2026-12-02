use std::borrow::Cow;

use crate::Result;
use crate::error::OpensearchClientError;
use crate::search::query::QueryKey;
use crate::search::query::{
    CreateQueryParams, TermCombine, create_query, generate_terms_must_query,
    generate_terms_must_query_for_fields,
};
use models_opensearch::OpenSearchEntityType;
use opensearch_query_builder::{
    BoolQueryBuilder, FieldSort, QueryType, Script, ScriptSort, ScriptSortType, SortOrder, SortType,
};

/// A macro for generating delegation methods that forward calls to an inner field
/// and return Self to maintain builder pattern chainability.
///
/// # Usage
/// ```rust
/// use opensearch_client::delegate_methods;
/// # struct Inner;
/// # impl Inner {
/// #     fn method1(self, _param: &str) -> Self { self }
/// #     fn method2(self, _param1: i32, _param2: bool) -> Self { self }
/// # }
///
/// struct Outer {
///     inner: Inner,
/// }
///
/// impl Outer {
///     delegate_methods! {
///         fn method1(param: &str) -> Self;
///         fn method2(param1: i32, param2: bool) -> Self;
///     }
/// }
/// ```
#[macro_export]
macro_rules! delegate_methods {
    ($(fn $method:ident($($param:ident: $param_type:ty),*) -> Self;)*) => {
        $(
            pub fn $method(mut self, $($param: $param_type),*) -> Self {
                self.inner = self.inner.$method($($param),*);
                self
            }
        )*
    };
}

/// Sort mode for the channel content endpoint.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ChannelSortMode {
    /// Sort by sent_at/updated_at (millis), entity_id as tiebreaker.
    #[default]
    Message,
    /// Sort by thread_id, message_id as tiebreaker.
    Thread,
}

/// Creates sort vec to sort by sent_at (preferred) or updated_at (fallback)
/// with entity_id, then message_id, as tiebreakers. Items without a timestamp
/// are pushed to the end. Sorts on the millisecond-resolution `*_millis`
/// fields. `.toEpochMilli()` normalizes to milliseconds.
///
/// Several hits share one entity_id where an index holds one document per
/// message (a channel's messages, an email thread's), so message_id keeps two
/// of them in one millisecond apart: without it, a page that ends between
/// them resumes after both. A hit without one is the only hit of its entity
/// and sorts first, before the [`MISSING_HIT_ID`](models_search_cursor::MISSING_HIT_ID) a cursor sends for it, so
/// the next page starts after it; `_last` would put it after that value and
/// return it again. `_first` also keeps the term ordinal comparison: any
/// other missing value compares every candidate's bytes, which cost mail
/// searches on dev about 5 ms a page.
pub(crate) fn updated_at_sort<'a>() -> Vec<SortType<'a>> {
    vec![
        SortType::ScriptSort(ScriptSort::new(
            Script::new(
                r#"if (doc.containsKey('sent_at_millis') && doc['sent_at_millis'].size() > 0) {
                    return doc['sent_at_millis'].value.toInstant().toEpochMilli();
                } else if (doc.containsKey('updated_at_millis') && doc['updated_at_millis'].size() > 0) {
                    return doc['updated_at_millis'].value.toInstant().toEpochMilli();
                } else {
                    return 0L;
                }"#,
            ),
            ScriptSortType::Number,
            SortOrder::Desc,
        )),
        SortType::Field(FieldSort::new("entity_id", SortOrder::Asc)),
        SortType::Field(
            FieldSort::new("message_id", SortOrder::Asc)
                .unmapped_type("keyword")
                .missing("_first"),
        ),
    ]
}

/// Sort vec for channel content with thread-grouped ordering.
/// `unmapped_type` lets the same sort apply to non-channel indices in mixed
/// unified search.
pub(crate) fn thread_sort<'a>() -> Vec<SortType<'a>> {
    vec![
        SortType::Field(FieldSort::new("thread_id", SortOrder::Desc).unmapped_type("keyword")),
        SortType::Field(FieldSort::new("message_id", SortOrder::Desc).unmapped_type("keyword")),
    ]
}

pub trait SearchQueryConfig {
    /// Key for item id
    const ID_KEY: &'static str = "entity_id";
    /// Key for user id. Required for `ids_only = false`; leave `None` for
    /// indices that only support `ids_only = true` (access comes from the
    /// caller-supplied id allowlist).
    const USER_ID_KEY: Option<&'static str> = None;
    /// Key for title
    const TITLE_KEY: &'static str;
    /// Content field
    const CONTENT_KEY: &'static str = "content";
    /// Fields searched for each content term; highlights still use `CONTENT_KEY`.
    const CONTENT_FIELDS: &'static [&'static str] = &[Self::CONTENT_KEY];
    /// A field of link URLs that each content term also matches, by the
    /// words of a URL ([`super::query::link_query`]).
    const LINK_FIELD: Option<&'static str> = None;
    /// The entity index for the search query
    const ENTITY_INDEX: OpenSearchEntityType;
}

#[derive(Default)]
pub struct SearchQueryBuilder<T: SearchQueryConfig> {
    /// The terms to search for
    pub terms: Vec<String>,
    /// The match type to use when searching
    /// Defaults to "exact"
    pub match_type: String,
    /// The page number to start at
    /// Defaults to 0
    pub page: u32,
    /// The page size to use
    /// Defaults to 10
    pub page_size: u32,
    /// The user id to search for
    pub user_id: String,
    /// Whether to collapse the results to be a single result per ID_KEY
    /// Defaults to false.
    pub collapse: bool,
    /// If true, only search over the set of ids instead of ids + user_id.
    /// Defaults to false.
    pub ids_only: bool,
    /// The ids to search for defaults to an empty vector
    pub ids: Vec<String>,
    /// How multi-term content queries combine.
    pub term_combine: TermCombine,
    /// Words and phrases a minus left out of the query: every item that
    /// would match one of them as a term is left out.
    pub excluded_terms: Vec<String>,
    _phantom: std::marker::PhantomData<T>,
}

impl<T: SearchQueryConfig> SearchQueryBuilder<T> {
    pub fn new(terms: Vec<String>) -> Self {
        Self {
            terms,
            match_type: "exact".to_string(), // default
            page: 0,
            page_size: 10,
            user_id: String::new(),
            collapse: false,
            ids_only: false,
            ids: Vec::new(),
            term_combine: TermCombine::default(),
            excluded_terms: Vec::new(),
            _phantom: std::marker::PhantomData,
        }
    }

    pub fn excluded_terms(mut self, excluded_terms: Vec<String>) -> Self {
        self.excluded_terms = excluded_terms;
        self
    }

    pub fn term_combine(mut self, term_combine: TermCombine) -> Self {
        self.term_combine = term_combine;
        self
    }

    pub fn match_type(mut self, match_type: &str) -> Self {
        self.match_type = match_type.to_string();
        self
    }

    pub fn page(mut self, page: u32) -> Self {
        self.page = page;
        self
    }

    pub fn page_size(mut self, page_size: u32) -> Self {
        self.page_size = page_size;
        self
    }

    pub fn user_id(mut self, user_id: &str) -> Self {
        self.user_id = user_id.to_string();
        self
    }

    pub fn collapse(mut self, collapse: bool) -> Self {
        self.collapse = collapse;
        self
    }

    pub fn ids_only(mut self, ids_only: bool) -> Self {
        self.ids_only = ids_only;
        self
    }

    pub fn ids(mut self, ids: Vec<String>) -> Self {
        self.ids = ids;
        self
    }

    /// Creates the filter query to filter results to only those a user has
    /// access to/has requested.
    /// This could either be a single term/terms query for ids_only or just user_id
    /// Or a bool query that contains both of these items
    pub(crate) fn build_filter_query<'a>(
        &'a self,
        user_id_key: Option<&str>,
    ) -> Result<QueryType<'a>> {
        if self.ids_only {
            // We only need to search over the entity ids provided
            if self.ids.is_empty() {
                return Err(OpensearchClientError::EmptyIdsWithIdsOnly(T::ENTITY_INDEX));
            }

            // Return just the id query to filter over
            Ok(QueryType::terms(T::ID_KEY.to_string(), self.ids.to_vec()))
        } else {
            let user_id_key =
                user_id_key.ok_or(OpensearchClientError::UserIdKeyRequired(T::ENTITY_INDEX))?;
            let user_id_query = QueryType::term(user_id_key.to_string(), self.user_id.clone());

            // If there are no ids provided we can return only the user id query to filter over
            if self.ids.is_empty() {
                return Ok(user_id_query);
            }

            // otherwise we need to build the filter bool query to contain both entity ids and user_id
            // Create a filter bool query that will ensure we only search over items that the user has access to
            let mut filter_bool_query = BoolQueryBuilder::new();

            // We should have either an entity_id match OR a user_id match
            filter_bool_query.minimum_should_match(1);

            filter_bool_query.should(QueryType::terms(T::ID_KEY.to_string(), self.ids.to_vec()));

            filter_bool_query.should(user_id_query);

            Ok(filter_bool_query.build().into())
        }
    }

    /// Builds the filters every query of this index carries, the items the
    /// user can reach and the index itself, with no term clause.
    pub fn build_access_bool_query<'a>(&'a self) -> Result<BoolQueryBuilder<'a>> {
        if self.ids_only && self.ids.is_empty() {
            return Err(OpensearchClientError::EmptyIdsWithIdsOnly(T::ENTITY_INDEX));
        }

        let mut access_bool_query = BoolQueryBuilder::new();

        // Filter over only items you have access to
        let filter_bool_query = self.build_filter_query(T::USER_ID_KEY)?;
        access_bool_query.filter(filter_bool_query);

        // Only search on the provided index
        access_bool_query.filter(QueryType::term("_index", T::ENTITY_INDEX.index_name()));

        Ok(access_bool_query)
    }

    /// Builds a content bool query
    pub fn build_content_bool_query<'a>(&'a self) -> Result<BoolQueryBuilder<'a>> {
        let mut access_bool_query = self.build_access_bool_query()?;

        let term_must_array: Vec<QueryType<'a>> = self.build_must_term_query()?;

        let mut inner_bool_query = BoolQueryBuilder::new();

        inner_bool_query.minimum_should_match(1);

        for must in term_must_array {
            inner_bool_query.should(must);
        }

        // Add in the inner bool query on content + owner to must of access bool query
        access_bool_query.must(inner_bool_query.build().into());

        Ok(access_bool_query)
    }

    pub fn build_must_term_query<'a>(&'a self) -> Result<Vec<QueryType<'a>>> {
        if self.terms.is_empty() {
            return Err(OpensearchClientError::NoTermsProvided);
        }

        let query_key = QueryKey::from_match_type(&self.match_type)?;

        let terms: Cow<'_, [&str]> =
            Cow::Owned(self.terms.iter().map(|t| t.as_str()).collect::<Vec<&str>>());

        let must_array = vec![super::query::generate_terms_must_query_for_fields(
            query_key,
            T::CONTENT_FIELDS,
            T::LINK_FIELD,
            terms,
            self.term_combine,
        )];

        Ok(must_array)
    }

    /// One query per excluded term, matching it against `field` as a search
    /// term matches there.
    pub(crate) fn excluded_field_queries<'a>(&self, field: &str) -> Result<Vec<QueryType<'a>>> {
        let query_key = QueryKey::from_match_type(&self.match_type)?;
        let queries = self.excluded_terms.iter().map(|term| {
            create_query(CreateQueryParams {
                query_key,
                field,
                term,
            })
        });
        Ok(queries.collect())
    }

    /// One query per excluded term, matching it against the content fields
    /// and links as a search term matches there.
    pub(crate) fn excluded_content_queries<'a>(&'a self) -> Result<Vec<QueryType<'a>>> {
        let query_key = QueryKey::from_match_type(&self.match_type)?;
        let queries = self.excluded_terms.iter().map(|term| {
            generate_terms_must_query_for_fields(
                query_key,
                T::CONTENT_FIELDS,
                T::LINK_FIELD,
                vec![term.as_str()],
                self.term_combine,
            )
        });
        Ok(queries.collect())
    }

    /// Builds a query targeting the title field (TITLE_KEY)
    pub fn build_title_term_query<'a>(&'a self) -> Result<QueryType<'a>> {
        self.build_field_term_query(T::TITLE_KEY)
    }

    /// Builds a query matching every term against one text field.
    pub fn build_field_term_query<'a>(&'a self, field: &'a str) -> Result<QueryType<'a>> {
        if self.terms.is_empty() {
            return Err(OpensearchClientError::NoTermsProvided);
        }

        let query_key = QueryKey::from_match_type(&self.match_type)?;
        let terms: Cow<'_, [&str]> =
            Cow::Owned(self.terms.iter().map(|t| t.as_str()).collect::<Vec<&str>>());

        Ok(generate_terms_must_query(
            query_key,
            field,
            terms,
            self.term_combine,
        ))
    }
}

#[cfg(test)]
mod test;
