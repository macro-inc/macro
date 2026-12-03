use super::*;
use crate::domain::ports::{MockNotificationService, MockPermissionService, MockPropertiesRepo};
use models_properties::EntityReference;

fn assignment(references: Vec<EntityReference>) -> Option<SetPropertyValue> {
    Some(SetPropertyValue::MultiEntityReference { references })
}

fn agent_reference() -> EntityReference {
    EntityReference::new(
        bot_id::CODEX_BOT_ID.into_storage_id().as_ref(),
        EntityType::User,
    )
}

#[tokio::test]
async fn agents_do_not_require_human_permission_or_notification_services() {
    let service = PropertiesServiceImpl::new(
        MockPropertiesRepo::new(),
        None::<MockPermissionService>,
        None::<MockNotificationService>,
    );

    service
        .handle_task_assignees_property(
            &Uuid::from_u128(1).to_string(),
            assignment(vec![agent_reference()]),
            Some(&MacroUserIdStr::parse_from_str("macro|assigner@example.com").unwrap()),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn project_agents_do_not_require_human_collaborator_grants() {
    let service = PropertiesServiceImpl::new(
        MockPropertiesRepo::new(),
        None::<MockPermissionService>,
        None::<MockNotificationService>,
    );
    let access = EditReceipt::dangerously_assert_authenticated_user(
        MacroUserIdStr::parse_from_str("macro|assigner@example.com").unwrap(),
        &Uuid::from_u128(1).to_string(),
        entity_access::domain::models::EntityType::Initiative,
    );
    service
        .handle_initiative_assignees_property(
            &access,
            &Some(PropertyValue::EntityRef(vec![agent_reference()])),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn mixed_assignments_grant_access_and_notify_only_humans() {
    let task_id = Uuid::from_u128(1);
    let assignee = MacroUserIdStr::parse_from_str("macro|assignee@example.com").unwrap();
    let assigner = MacroUserIdStr::parse_from_str("macro|assigner@example.com").unwrap();
    let mut repo = MockPropertiesRepo::new();
    repo.expect_get_entity_property_value()
        .times(1)
        .returning(|_, _, _| Box::pin(async { Ok(None) }));

    let mut permissions = MockPermissionService::new();
    let expected_assignee = assignee.clone();
    permissions
        .expect_grant_permissions_to_task()
        .times(1)
        .withf(move |users, id| users == [expected_assignee.clone()] && id == task_id.to_string())
        .returning(|_, _| Box::pin(async { Ok(()) }));

    let mut notifications = MockNotificationService::new();
    let expected_assignee = assignee.clone();
    let expected_assigner = assigner.clone();
    notifications
        .expect_send_task_assigned()
        .times(1)
        .withf(move |notification| {
            notification.task_id == task_id
                && notification.recipient_ids == [expected_assignee.clone()]
                && notification.assigned_by == expected_assigner
        })
        .returning(|_| Box::pin(async { Ok(()) }));

    let service = PropertiesServiceImpl::new(repo, Some(permissions), Some(notifications));
    service
        .handle_task_assignees_property(
            &task_id.to_string(),
            assignment(vec![
                agent_reference(),
                EntityReference::new(assignee.as_ref(), EntityType::User),
            ]),
            Some(&assigner),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn malformed_agent_and_non_user_references_are_rejected_before_side_effects() {
    for reference in [
        EntityReference::new("bot|invalid", EntityType::User),
        EntityReference::new(
            bot_id::CODEX_BOT_ID.into_storage_id().as_ref(),
            EntityType::Document,
        ),
        EntityReference::new("macro|assignee@example.com", EntityType::Document),
    ] {
        let service = PropertiesServiceImpl::new(
            MockPropertiesRepo::new(),
            Some(MockPermissionService::new()),
            Some(MockNotificationService::new()),
        );
        let result = service
            .handle_task_assignees_property(
                &Uuid::from_u128(1).to_string(),
                assignment(vec![reference]),
                Some(&MacroUserIdStr::parse_from_str("macro|assigner@example.com").unwrap()),
            )
            .await;

        assert!(matches!(result, Err(PropertiesErr::Validation(_))));
    }
}

fn task_edit(user: &MacroUserIdStr<'static>) -> EditReceipt {
    EditReceipt::dangerously_assert_authenticated_user(
        user.clone(),
        &Uuid::from_u128(1).to_string(),
        entity_access::domain::models::EntityType::Document,
    )
}

fn project_reference(entity_id: &str, entity_type: EntityType) -> Option<PropertyValue> {
    Some(PropertyValue::EntityRef(vec![EntityReference::new(
        entity_id,
        entity_type,
    )]))
}

#[tokio::test]
async fn joining_a_project_requires_project_edit_access_and_stores_the_canonical_id() {
    let user = MacroUserIdStr::parse_from_str("macro|assigner@example.com").unwrap();
    let project = Uuid::from_u128(0xABCDEF);
    let mut permissions = MockPermissionService::new();
    let expected_user = user.clone();
    permissions
        .expect_mint_edit_receipt()
        .once()
        .withf(move |user, id, entity_type| {
            *user == expected_user
                && id == project.to_string()
                && *entity_type == entity_access::domain::models::EntityType::Initiative
        })
        .returning(|user, id, entity_type| {
            let receipt = EditReceipt::dangerously_assert_authenticated_user(
                user.clone().into_owned(),
                id,
                entity_type,
            );
            Box::pin(async move { Ok(receipt) })
        });
    let service = PropertiesServiceImpl::new(
        MockPropertiesRepo::new(),
        Some(permissions),
        None::<MockNotificationService>,
    );

    let value = service
        .validate_task_project(
            &task_edit(&user),
            project_reference(&project.to_string().to_uppercase(), EntityType::Initiative),
        )
        .await
        .unwrap();
    assert_eq!(
        value,
        project_reference(&project.to_string(), EntityType::Initiative)
    );
}

#[tokio::test]
async fn joining_a_project_without_project_edit_access_is_denied() {
    let user = MacroUserIdStr::parse_from_str("macro|assigner@example.com").unwrap();
    let mut permissions = MockPermissionService::new();
    permissions
        .expect_mint_edit_receipt()
        .once()
        .returning(|_, _, _| Box::pin(async { Err(anyhow::anyhow!("view only")) }));
    let service = PropertiesServiceImpl::new(
        MockPropertiesRepo::new(),
        Some(permissions),
        None::<MockNotificationService>,
    );

    let result = service
        .validate_task_project(
            &task_edit(&user),
            project_reference(&Uuid::from_u128(2).to_string(), EntityType::Initiative),
        )
        .await;
    assert!(matches!(result, Err(PropertiesErr::PermissionDenied)));
}

#[tokio::test]
async fn leaving_a_project_needs_only_task_edit_access() {
    let user = MacroUserIdStr::parse_from_str("macro|assigner@example.com").unwrap();
    // No permission service: clearing must not check the project.
    let service = PropertiesServiceImpl::new(
        MockPropertiesRepo::new(),
        None::<MockPermissionService>,
        None::<MockNotificationService>,
    );
    for value in [None, Some(PropertyValue::EntityRef(vec![]))] {
        assert_eq!(
            service
                .validate_task_project(&task_edit(&user), value.clone())
                .await
                .unwrap(),
            value
        );
    }
}

#[tokio::test]
async fn project_values_must_name_one_project() {
    let user = MacroUserIdStr::parse_from_str("macro|assigner@example.com").unwrap();
    let service = PropertiesServiceImpl::new(
        MockPropertiesRepo::new(),
        None::<MockPermissionService>,
        None::<MockNotificationService>,
    );
    let project = Uuid::from_u128(2).to_string();
    for value in [
        project_reference(&project, EntityType::Document),
        project_reference("not-a-uuid", EntityType::Initiative),
        Some(PropertyValue::EntityRef(vec![
            EntityReference::new(&project, EntityType::Initiative),
            EntityReference::new(Uuid::from_u128(3).to_string(), EntityType::Initiative),
        ])),
    ] {
        assert!(matches!(
            service
                .validate_task_project(&task_edit(&user), value)
                .await,
            Err(PropertiesErr::Validation(_))
        ));
    }
}

#[test]
fn hidden_review_falls_back_before_the_current_status_noop() {
    use models_properties::shared::status::{EffectiveStatus, StatusCategory, StatusLifecycle};
    let review = Uuid::from_u128(3);
    let started = Uuid::from_u128(2);
    let statuses = [
        EffectiveStatus::new(
            review,
            StatusCategory::InReview,
            StatusLifecycle::Active,
            true,
            false,
            true,
        ),
        EffectiveStatus::new(
            started,
            StatusCategory::Started,
            StatusLifecycle::Active,
            true,
            true,
            true,
        ),
    ];
    assert_eq!(
        resolve_status_transition(
            Some(review),
            StatusCategory::InReview,
            &statuses,
            &[(StatusCategory::Started, started)],
        )
        .unwrap(),
        Some(started)
    );
}

#[test]
fn category_noop_retains_the_precise_custom_option() {
    use models_properties::shared::status::{EffectiveStatus, StatusCategory, StatusLifecycle};
    let selected = Uuid::from_u128(99);
    let default = Uuid::from_u128(4);
    let statuses = [
        EffectiveStatus::new(
            selected,
            StatusCategory::Completed,
            StatusLifecycle::Active,
            true,
            true,
            false,
        ),
        EffectiveStatus::new(
            default,
            StatusCategory::Completed,
            StatusLifecycle::Active,
            true,
            true,
            true,
        ),
    ];
    assert_eq!(
        resolve_status_transition(
            Some(selected),
            StatusCategory::Completed,
            &statuses,
            &[(StatusCategory::Completed, default)],
        )
        .unwrap(),
        None
    );
    assert_eq!(
        resolve_status_transition(
            None,
            StatusCategory::Completed,
            &statuses,
            &[(StatusCategory::Completed, selected)],
        )
        .unwrap(),
        Some(selected)
    );
}

#[test]
fn disabled_cancel_refuses_even_an_existing_canceled_status() {
    use models_properties::shared::status::{EffectiveStatus, StatusCategory, StatusLifecycle};
    let canceled = Uuid::from_u128(5);
    let statuses = [EffectiveStatus::new(
        canceled,
        StatusCategory::Canceled,
        StatusLifecycle::Active,
        true,
        false,
        true,
    )];
    assert!(matches!(
        resolve_status_transition(
            Some(canceled),
            StatusCategory::Canceled,
            &statuses,
            &[(StatusCategory::Canceled, canceled)],
        ),
        Err(PropertiesErr::StatusActionUnavailable)
    ));
}

#[test]
fn duplicate_keeps_the_canceled_default_and_its_existing_selection() {
    use models_properties::shared::status::StatusLifecycle;
    let statuses: Vec<_> = StatusOption::ALL
        .iter()
        .map(|status| {
            EffectiveStatus::new(
                status.uuid(),
                status.category(),
                StatusLifecycle::Active,
                true,
                true,
                true,
            )
        })
        .collect();
    let defaults: Vec<_> = StatusOption::ALL
        .iter()
        .map(|status| (status.category(), status.uuid()))
        .collect();
    assert_eq!(
        resolve_status_transition(
            Some(StatusOption::IN_PROGRESS_UUID),
            StatusCategory::Canceled,
            &statuses,
            &defaults
        )
        .unwrap(),
        Some(StatusOption::CANCELED_UUID)
    );
    assert_eq!(
        resolve_status_transition(
            Some(StatusOption::DUPLICATE_UUID),
            StatusCategory::Canceled,
            &statuses,
            &defaults
        )
        .unwrap(),
        None
    );
}

fn backlog_write_repo(expect_write: bool) -> MockPropertiesRepo {
    use document_sub_type::DocumentSubType;
    use models_properties::service::property_definition::PropertyDefinition;
    use models_properties::{DataType, PropertyOwner};
    let mut repo = MockPropertiesRepo::new();
    repo.expect_get_document_sub_types().returning(|_| {
        Box::pin(async {
            Ok(std::collections::HashMap::from([(
                Uuid::from_u128(1),
                DocumentSubType::Task,
            )]))
        })
    });
    repo.expect_get_property_definition().returning(|_| {
        Box::pin(async {
            Ok(Some(PropertyDefinition {
                id: SystemPropertyKey::STATUS_UUID,
                owner: PropertyOwner::System,
                display_name: "Status".into(),
                data_type: DataType::SelectString,
                is_multi_select: false,
                specific_entity_type: None,
                created_at: chrono::Utc::now(),
                updated_at: chrono::Utc::now(),
                is_system: true,
                is_metadata: false,
            }))
        })
    });
    repo.expect_count_valid_property_options()
        .times(usize::from(expect_write))
        .returning(|_, _| Box::pin(async { Ok(1) }));
    repo.expect_upsert_entity_property()
        .times(usize::from(expect_write))
        .returning(|entity_id, entity_type, definition, value| {
            let property = EntityProperty {
                id: Uuid::from_u128(2),
                entity_id: entity_id.into(),
                entity_type,
                property_definition_id: definition,
                created_at: chrono::Utc::now(),
                updated_at: chrono::Utc::now(),
            };
            Box::pin(async move {
                Ok(crate::domain::model::EntityPropertyMutationSnapshot {
                    property,
                    value,
                    previous_value: None,
                })
            })
        });
    repo
}

#[derive(Debug)]
struct FixedBacklogRollout(bool);

impl system_properties::TaskStatusRollout for FixedBacklogRollout {
    fn backlog_enabled(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = bool> + Send + '_>> {
        Box::pin(async move { self.0 })
    }
}

#[tokio::test]
async fn generic_status_write_rejects_backlog_without_a_rollout() {
    for option_id in [StatusOption::BACKLOG_UUID, StatusOption::DUPLICATE_UUID] {
        let service = PropertiesServiceImpl::new(
            backlog_write_repo(false),
            None::<MockPermissionService>,
            None::<MockNotificationService>,
        );
        let user = MacroUserIdStr::parse_from_str("macro|writer@example.com").unwrap();
        let result = service
            .set_entity_property(
                &task_edit(&user),
                SystemPropertyKey::STATUS_UUID,
                Some(SetPropertyValue::SelectOption { option_id }),
            )
            .await;
        assert!(matches!(
            result,
            Err(PropertiesErr::StatusActionUnavailable)
        ));
    }
}

#[tokio::test]
async fn replacing_the_event_broker_keeps_backlog_rollout_permissions() {
    let service = PropertiesServiceImpl::new(
        backlog_write_repo(true),
        None::<MockPermissionService>,
        None::<MockNotificationService>,
    )
    .with_task_status_rollout(std::sync::Arc::new(FixedBacklogRollout(true)))
    .with_event_broker(macro_event_broker::NoopMacroEventBroker);
    let user = MacroUserIdStr::parse_from_str("macro|writer@example.com").unwrap();
    let result = service
        .set_entity_property(
            &task_edit(&user),
            SystemPropertyKey::STATUS_UUID,
            Some(SetPropertyValue::SelectOption {
                option_id: StatusOption::BACKLOG_UUID,
            }),
        )
        .await
        .unwrap();
    assert_eq!(
        result.value,
        Some(PropertyValue::SelectOption(vec![
            StatusOption::BACKLOG_UUID
        ]))
    );
}

#[tokio::test]
async fn a_backlog_transition_noop_still_requires_the_rollout() {
    use models_properties::service::property_option::{PropertyOption, PropertyOptionValue};
    for enabled in [false, true] {
        let mut repo = backlog_write_repo(false);
        repo.expect_get_entity_property_value()
            .returning(|_, _, _| {
                Box::pin(async {
                    Ok(Some(PropertyValue::SelectOption(vec![
                        StatusOption::BACKLOG_UUID,
                    ])))
                })
            });
        repo.expect_get_property_options().returning(|_| {
            Box::pin(async {
                Ok(vec![PropertyOption {
                    id: StatusOption::BACKLOG_UUID,
                    property_definition_id: SystemPropertyKey::STATUS_UUID,
                    display_order: -1,
                    value: PropertyOptionValue::String("Backlog".into()),
                    color: None,
                    status_metadata: models_properties::shared::status::StatusOptionMetadata::from_stored_category(Some("backlog")),
                    created_at: chrono::Utc::now(),
                    updated_at: chrono::Utc::now(),
                }])
            })
        });
        let service = PropertiesServiceImpl::new(
            repo,
            None::<MockPermissionService>,
            None::<MockNotificationService>,
        )
        .with_task_status_rollout(std::sync::Arc::new(FixedBacklogRollout(enabled)));
        let user = MacroUserIdStr::parse_from_str("macro|writer@example.com").unwrap();
        let result = service
            .perform_task_status_transition(&task_edit(&user), StatusCategory::Backlog, None)
            .await;
        if enabled {
            assert!(matches!(result, Ok(false)));
        } else {
            assert!(matches!(
                result,
                Err(PropertiesErr::StatusActionUnavailable)
            ));
        }
    }
}

#[tokio::test]
async fn task_status_writes_reject_unsupported_catalog_options_before_persistence() {
    for option_id in [
        Uuid::from_u128(0x00000001_0000_0000_0002_000000000008),
        Uuid::from_u128(99),
    ] {
        let service = PropertiesServiceImpl::new(
            backlog_write_repo(false),
            None::<MockPermissionService>,
            None::<MockNotificationService>,
        );
        let user = MacroUserIdStr::parse_from_str("macro|writer@example.com").unwrap();
        assert!(matches!(
            service
                .set_entity_property(
                    &task_edit(&user),
                    SystemPropertyKey::STATUS_UUID,
                    Some(SetPropertyValue::SelectOption { option_id }),
                )
                .await,
            Err(PropertiesErr::StatusActionUnavailable)
        ));
    }
}
