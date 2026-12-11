//! Holds an account manager to its grant's scope for the entity in hand.
//!
//! The route catalog (`account_manager_scope::requirement`) admits a manager
//! to routes shared by several kinds, such as `/documents/{id}`, when its
//! grant reaches any of them; each access extractor then checks the kind it
//! actually loaded, so a manager with `documents` can't open a task.

#[cfg(test)]
mod test;

use axum::http::StatusCode;
use document_sub_type::DocumentSubType;
use entity_access_core::models::EntityType;
use macro_authorization_core::models::{
    AccountManagerScope, CredentialOrigin, MacroAuthorization, ScopeSet,
};

use super::ExtractorError;

/// The scopes, any one of which reaches a document of `sub_type`.
pub fn document_scopes(sub_type: Option<DocumentSubType>) -> ScopeSet {
    match sub_type {
        Some(DocumentSubType::Task) => ScopeSet::of(&[AccountManagerScope::Tasks]),
        Some(
            DocumentSubType::Snippet
            | DocumentSubType::Skill
            | DocumentSubType::InitiativeDescription,
        )
        | None => ScopeSet::of(&[AccountManagerScope::Documents]),
    }
}

/// The scopes, any one of which reaches an entity of `entity_type`. A
/// document whose kind isn't known here could be a task, so either document
/// scope reaches it. Empty when no scope reaches the kind.
pub fn entity_scopes(entity_type: EntityType) -> ScopeSet {
    use AccountManagerScope::*;
    match entity_type {
        EntityType::Document => ScopeSet::of(&[Documents, Tasks]),
        EntityType::Project | EntityType::Skill => ScopeSet::of(&[Documents]),
        EntityType::Channel | EntityType::ChannelMessage => ScopeSet::of(&[Channels]),
        EntityType::EmailThread => ScopeSet::of(&[MailRead]),
        EntityType::CalendarEvent => ScopeSet::of(&[Calendar]),
        EntityType::Database | EntityType::DatabaseRow => ScopeSet::of(&[Databases]),
        EntityType::User
        | EntityType::Chat
        | EntityType::Team
        | EntityType::Call
        | EntityType::ForeignEntity
        | EntityType::StaticFile
        | EntityType::CrmCompany
        | EntityType::CrmContact
        | EntityType::CrmPipeline
        | EntityType::Reminder
        | EntityType::Harness
        | EntityType::AgentSession
        | EntityType::ScheduledAction
        | EntityType::Initiative
        | EntityType::Form
        | EntityType::ExternalChat => ScopeSet::EMPTY,
    }
}

/// Refuse an account manager whose grant reaches none of `reaching`, the
/// scopes that reach the entity: 403, naming them when the person could add
/// one. Every other principal passes.
pub fn refuse_out_of_scope(
    authorization: Option<&MacroAuthorization>,
    reaching: ScopeSet,
) -> Result<(), ExtractorError> {
    let Some(MacroAuthorization::User(user)) = authorization else {
        return Ok(());
    };
    let CredentialOrigin::AccountManager(credential) = &user.origin else {
        return Ok(());
    };
    let Err(refusal) = account_manager_scope::Requirement::AnyOf(reaching).check(credential.scopes)
    else {
        return Ok(());
    };
    tracing::info!(
        grant_id = %credential.grant_id,
        scope_refused = %reaching,
        "refused an account manager an entity outside its grant's scopes"
    );
    Err(ExtractorError::Authorization {
        status: StatusCode::FORBIDDEN,
        message: refusal.to_string().into(),
        account_manager_scope: (!reaching.is_empty()).then_some(reaching),
    })
}
