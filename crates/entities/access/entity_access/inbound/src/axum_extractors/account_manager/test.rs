use super::*;

#[test]
fn a_task_needs_tasks_and_every_other_document_needs_documents() {
    assert_eq!(
        document_scopes(Some(DocumentSubType::Task)),
        ScopeSet::of(&[AccountManagerScope::Tasks])
    );
    for sub_type in [
        None,
        Some(DocumentSubType::Snippet),
        Some(DocumentSubType::Skill),
        Some(DocumentSubType::InitiativeDescription),
    ] {
        assert_eq!(
            document_scopes(sub_type),
            ScopeSet::of(&[AccountManagerScope::Documents]),
            "{sub_type:?}"
        );
    }
}

#[test]
fn each_entity_kind_needs_its_area_and_the_rest_need_what_no_grant_has() {
    use AccountManagerScope::*;
    for (entity_type, scopes) in [
        (EntityType::Document, ScopeSet::of(&[Documents, Tasks])),
        (EntityType::Project, ScopeSet::of(&[Documents])),
        (EntityType::Channel, ScopeSet::of(&[Channels])),
        (EntityType::EmailThread, ScopeSet::of(&[MailRead])),
        (EntityType::CalendarEvent, ScopeSet::of(&[Calendar])),
        (EntityType::Database, ScopeSet::of(&[Databases])),
        (EntityType::DatabaseRow, ScopeSet::of(&[Databases])),
        (EntityType::Chat, ScopeSet::EMPTY),
        (EntityType::Call, ScopeSet::EMPTY),
        (EntityType::AgentSession, ScopeSet::EMPTY),
        (EntityType::Form, ScopeSet::EMPTY),
        (EntityType::ExternalChat, ScopeSet::EMPTY),
        (EntityType::Initiative, ScopeSet::EMPTY),
        (EntityType::ScheduledAction, ScopeSet::EMPTY),
        (EntityType::CrmCompany, ScopeSet::EMPTY),
    ] {
        assert_eq!(entity_scopes(entity_type), scopes, "{entity_type:?}");
    }
}

#[test]
fn only_an_account_manager_is_held_to_scopes() {
    assert!(refuse_out_of_scope(None, ScopeSet::EMPTY).is_ok());
}
