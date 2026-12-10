//! Outbound adapter implementing [`SkillSearcher`] via DSS internal search.

use std::sync::Arc;

use cowlike::CowLike;
use document_storage_rpc::{DynSearch, UnifiedSearchQuery};
use document_sub_type::DocumentSubType;
use item_filters::{DocumentFilters, EntityFilters};
use macro_user_id::user_id::MacroUserIdStr;
use search_types::unified::{
    UnifiedSearchIndex, UnifiedSearchRequest, UnifiedSearchResponseItem,
    entity_filters_from_include,
};

use skills_core::model::{SkillError, SkillMatchType, SkillSummary};
use skills_core::ports::SkillSearcher;

/// Maximum number of skills returned from a single search.
const PAGE_SIZE: u32 = 50;

/// [`SkillSearcher`] implementation backed by DSS internal search. The search
/// service enforces per-user access control, so only skills the user can view
/// are returned.
#[derive(Clone)]
pub struct SearchServiceSkillSearcher {
    client: Arc<dyn DynSearch>,
}

impl SearchServiceSkillSearcher {
    /// Create a new searcher from a DSS search client or in-process adapter.
    pub fn new(client: Arc<dyn DynSearch>) -> Self {
        Self { client }
    }
}

impl SkillSearcher for SearchServiceSkillSearcher {
    #[tracing::instrument(skip(self), err)]
    async fn search_skills_by_name(
        &self,
        user_id: &MacroUserIdStr<'_>,
        query: &str,
        match_type: SkillMatchType,
    ) -> Result<Vec<SkillSummary>, SkillError> {
        let base_filters = EntityFilters {
            document_filters: DocumentFilters {
                sub_types: vec![DocumentSubType::Skill.to_string()],
                ..Default::default()
            },
            ..Default::default()
        };

        let request = UnifiedSearchRequest {
            query: query.to_owned(),
            match_type: match match_type {
                SkillMatchType::Partial => search_types::MatchType::Partial,
                SkillMatchType::Exact => search_types::MatchType::Exact,
            },
            filters: entity_filters_from_include(vec![UnifiedSearchIndex::Documents], base_filters),
            search_on: search_types::SearchOn::Name,
            include_crm: false,
            calendar_event_scope: Default::default(),
            term_matching: search_types::TermMatching::All,
            collapse: None,
            time_zone: None,
        };

        let response = self
            .client
            .search_unified(UnifiedSearchQuery {
                acting_user: user_id.clone().into_owned(),
                request,
                cursor: None,
                page_size: PAGE_SIZE,
            })
            .await
            .map_err(|error| SkillError::SearchFailed(anyhow::Error::from_boxed(error)))?;

        Ok(response
            .results
            .into_iter()
            .filter_map(|item| match item {
                UnifiedSearchResponseItem::Document(doc) => Some(SkillSummary {
                    document_id: doc.extra.id,
                    name: doc.extra.document_name,
                    description: None,
                    updated_at: doc.metadata.as_ref().map(|m| m.updated_at),
                }),
                _ => None,
            })
            .collect())
    }
}
