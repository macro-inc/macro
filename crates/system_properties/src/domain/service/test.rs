use super::*;

#[test]
fn backlog_is_an_unfinished_builtin_without_changing_existing_aliases() {
    let backlog = StatusOption::try_from("Backlog").unwrap();
    assert_eq!(backlog, StatusOption::Backlog);
    assert_eq!(StatusOption::try_from("backlog").unwrap(), backlog);
    assert_eq!(StatusOption::from_uuid(backlog.uuid()), Some(backlog));
    assert_eq!(backlog.display_value(), "Backlog");
    assert!(!backlog.category().is_closed());
    assert!(!backlog.category().is_active_work());
    assert_eq!(StatusOption::ALL[0], backlog);
    assert_eq!(
        StatusOption::try_from("not_started").unwrap(),
        StatusOption::NotStarted
    );
}

#[test]
fn duplicate_is_canceled_and_uses_the_stable_id() {
    let duplicate = StatusOption::try_from("duplicate").unwrap();
    assert_eq!(StatusOption::try_from("Duplicate").unwrap(), duplicate);
    assert_eq!(
        duplicate.uuid(),
        uuid::Uuid::from_u128(0x00000001_0000_0000_0002_000000000007)
    );
    assert!(duplicate.category().is_closed());
    assert!(!duplicate.category().is_completed());
    assert!(!duplicate.category().is_unresolved());
    let value = serde_json::json!({"type": "SelectOption", "value": [duplicate.uuid()]});
    assert!(
        crate::domain::model::validate_task_status_copy_value(
            SystemPropertyKey::STATUS_UUID,
            &value
        )
        .is_ok()
    );
}

#[test]
fn initiatives_share_task_property_definitions_and_null_defaults() {
    let task_rows = collect_task_property_rows("task");
    let initiative_rows = collect_required_property_rows("initiative", EntityType::Initiative);

    assert_eq!(initiative_rows.len(), 4);
    for key in [
        SystemPropertyKey::Status,
        SystemPropertyKey::Priority,
        SystemPropertyKey::Assignees,
        SystemPropertyKey::DueDate,
    ] {
        let row = initiative_rows
            .iter()
            .find(|row| row.property_definition_id() == key.uuid())
            .unwrap();
        let task_row = task_rows
            .iter()
            .find(|row| row.property_definition_id() == key.uuid())
            .unwrap();
        assert_eq!(row.entity_id(), "initiative");
        assert_eq!(row.entity_type(), EntityType::Initiative);
        assert_eq!(row.values(), task_row.values());
        assert!(row.values().is_null());
        assert!(SystemPropertyKey::is_required_for_entity(
            key.uuid(),
            EntityType::Initiative
        ));
        assert!(!SystemPropertyKey::is_required_for_entity(
            key.uuid(),
            EntityType::Project
        ));
    }
    assert!(!SystemPropertyKey::is_required_for_entity(
        SystemPropertyKey::PARENT_TASK_UUID,
        EntityType::Initiative,
    ));
}

#[test]
fn crm_record_rows_reference_companies_and_contacts() {
    let company_id = uuid::Uuid::from_u128(1);
    let contact_id = uuid::Uuid::from_u128(2);
    let rows = collect_crm_record_rows(CrmRecordLink {
        entity_id: "call".to_string(),
        entity_type: EntityType::CallRecord,
        company_ids: vec![company_id],
        contact_ids: vec![contact_id],
    });

    assert_eq!(rows.len(), 2);
    let companies = &rows[0];
    assert_eq!(companies.entity_id(), "call");
    assert_eq!(companies.entity_type(), EntityType::CallRecord);
    assert_eq!(
        companies.property_definition_id(),
        SystemPropertyKey::COMPANIES_UUID
    );
    assert_eq!(
        companies.values(),
        &serde_json::json!({
            "type": "EntityReference",
            "value": [{ "entity_type": "COMPANY", "entity_id": company_id.to_string() }]
        })
    );
    let contacts = &rows[1];
    assert_eq!(
        contacts.property_definition_id(),
        SystemPropertyKey::CONTACTS_UUID
    );
    assert_eq!(
        contacts.values(),
        &serde_json::json!({
            "type": "EntityReference",
            "value": [{ "entity_type": "CONTACT", "entity_id": contact_id.to_string() }]
        })
    );
}

#[test]
fn crm_record_rows_skip_empty_lists() {
    let rows = collect_crm_record_rows(CrmRecordLink {
        entity_id: "task".to_string(),
        entity_type: EntityType::Task,
        company_ids: vec![uuid::Uuid::from_u128(1)],
        contact_ids: Vec::new(),
    });

    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].property_definition_id(),
        SystemPropertyKey::COMPANIES_UUID
    );
}

#[test]
fn copy_rejects_malformed_status() {
    let value = serde_json::json!({"type": "SelectOption", "value": [
        StatusOption::NOT_STARTED_UUID, StatusOption::BACKLOG_UUID,
    ]});
    assert!(
        crate::domain::model::validate_task_status_copy_value(
            SystemPropertyKey::STATUS_UUID,
            &value
        )
        .is_err()
    );
    assert!(
        crate::domain::model::validate_task_status_copy_value(
            SystemPropertyKey::PRIORITY_UUID,
            &value
        )
        .is_ok()
    );
}
