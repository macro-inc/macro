//! Outbound adapter implementing [`SkillLister`] via the soup service.

use std::sync::Arc;

use cowlike::CowLike;
use document_sub_type::DocumentSubType;
use email_core::models::PreviewView;
use filter_ast::Expr;
use item_filters::ast::{
    EntityFilterAst, calendar_event::CalendarEventLiteral, call::CallLiteral,
    channel::ChannelLiteral, channel::ChannelThreadLiteral, chat::ChatLiteral,
    crm_company::CrmCompanyLiteral, document::DocumentLiteral, email::EmailLiteral,
    foreign_entity::ForeignEntityLiteral, project::ProjectLiteral,
};
use macro_user_id::user_id::MacroUserIdStr;
use pagination_types::{SimpleSortMethod, TypeEraseCursor};
use soup_types::item::SoupItem;
use uuid::Uuid;
use {
    soup_core::models::SoupQuery, soup_core::models::SoupRequest,
    soup_core::models::SoupSortDirection, soup_core::models::SoupType,
    soup_core::ports::SoupService,
};

use skills_core::model::{SkillError, SkillSummary};
use skills_core::ports::SkillLister;

/// Largest Soup page a skill listing asks for.
const MAX_SOUP_PAGE: u16 = 500;

/// [`SkillLister`] implementation backed by the soup service, which enforces
/// per-user access control on results. Lists documents with the `skill` sub
/// type, most recently updated first.
pub struct SoupSkillLister<S> {
    soup: Arc<S>,
}

impl<S> SoupSkillLister<S> {
    /// Create a new lister from a soup service.
    pub fn new(soup: Arc<S>) -> Self {
        Self { soup }
    }
}

impl<S> Clone for SoupSkillLister<S> {
    fn clone(&self) -> Self {
        Self {
            soup: self.soup.clone(),
        }
    }
}

/// Filter AST matching only documents with the `skill` sub type: every other
/// entity type is force-filtered to the nil id so soup skips it entirely.
fn skill_only_filter() -> EntityFilterAst {
    EntityFilterAst {
        favorites_only: None,
        crm_association: None,
        document_filter: Some(Arc::new(Expr::val(DocumentLiteral::SubType(
            DocumentSubType::Skill,
        )))),
        project_filter: Some(Arc::new(Expr::val(ProjectLiteral::ProjectId(Uuid::nil())))),
        chat_filter: Some(Arc::new(Expr::val(ChatLiteral::ChatId(Uuid::nil())))),
        email_filter: item_filters::ast::EmailFilterAst {
            tree: Some(Arc::new(Expr::val(EmailLiteral::ThreadId(Uuid::nil())))),
            crm_scope: None,
        },
        channel_filter: Some(Arc::new(Expr::val(ChannelLiteral::ChannelId(Uuid::nil())))),
        channel_thread_filter: Some(Arc::new(Expr::val(ChannelThreadLiteral::ThreadId(
            Uuid::nil(),
        )))),
        call_filter: Some(Arc::new(Expr::val(CallLiteral::CallId(Uuid::nil())))),
        crm_company_filter: Some(Arc::new(Expr::val(CrmCompanyLiteral::Id(Uuid::nil())))),
        crm_contact_filter: None,
        foreign_entity_filter: Some(Arc::new(Expr::val(ForeignEntityLiteral::Id(Uuid::nil())))),
        calendar_event_filter: Some(Arc::new(Expr::val(CalendarEventLiteral::Id(Uuid::nil())))),
        // Reminders are opt-in: leaving the filter empty excludes them.
        github_pull_request_filter: None,
        initiative_filter: None,
        // Agent sessions and database rows are opt-in as well.
        agent_session_filter: None,
        database_row_filter: None,
        database_filter: None,
        form_filter: None,
        properties_filter: None,
    }
}

impl<S: SoupService> SkillLister for SoupSkillLister<S> {
    #[tracing::instrument(skip(self), err)]
    async fn list_skills(
        &self,
        user_id: &MacroUserIdStr<'_>,
        limit: u16,
    ) -> Result<Vec<SkillSummary>, SkillError> {
        let result = self
            .soup
            .get_user_soup(
                SoupRequest {
                    // Expanded includes documents reachable via project access, and
                    // is the only soup type that supports AST item filters (the
                    // unexpanded repo path rejects them as not implemented).
                    soup_type: SoupType::Expanded,
                    limit: limit.clamp(1, MAX_SOUP_PAGE),
                    cursor: SoupQuery::new_sort_simple(
                        SimpleSortMethod::UpdatedAt,
                        skill_only_filter(),
                    ),
                    user: user_id.copied().into_owned(),
                    // Most recently updated first.
                    sort_direction: SoupSortDirection::default(),
                    // Emails are force-filtered out above, so the preview view
                    // and inbox links never come into play.
                    email_preview_view: PreviewView::default(),
                    link_ids: Vec::new(),
                },
                None,
            )
            .await
            .map_err(|e| SkillError::ListFailed(e.into()))?;

        Ok(result
            .type_erase()
            .items
            .into_iter()
            .filter_map(|item| match item {
                SoupItem::Document(doc) => Some(SkillSummary {
                    document_id: doc.id,
                    name: doc.name,
                    description: None,
                    updated_at: Some(doc.updated_at),
                }),
                _ => None,
            })
            .collect())
    }
}
