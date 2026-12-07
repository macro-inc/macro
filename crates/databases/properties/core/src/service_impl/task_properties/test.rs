use super::*;
use crate::ports::{MockNotificationService, MockPermissionService, MockPropertiesRepo};
use properties_types::EntityReference;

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
        entity_access_core::models::EntityType::Initiative,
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
        entity_access_core::models::EntityType::Document,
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
                && *entity_type == entity_access_core::models::EntityType::Initiative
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

#[tokio::test]
async fn dependency_removal_requires_edit_only_on_changed_dependents() {
    let user = MacroUserIdStr::parse_from_str("macro|assigner@example.com").unwrap();
    let endpoint = Uuid::from_u128(2);
    for key in [
        SystemPropertyKey::DEPENDS_ON_UUID,
        SystemPropertyKey::BLOCKING_UUID,
    ] {
        let mut repo = MockPropertiesRepo::new();
        repo.expect_task_dependency_targets()
            .once()
            .returning(move |_, _| Box::pin(async move { Ok(vec![endpoint]) }));
        repo.expect_link_task_dependencies()
            .times(usize::from(key == SystemPropertyKey::DEPENDS_ON_UUID))
            .returning(|_, _, _, _| Box::pin(async { Ok(TaskDependencyLinkOutcome::Stale) }));
        let mut permissions = MockPermissionService::new();
        permissions.expect_mint_document_view_receipts().never();
        permissions
            .expect_mint_document_edit_receipts()
            .times(usize::from(key == SystemPropertyKey::BLOCKING_UUID))
            .withf(move |_, ids| ids == [endpoint])
            .returning(|_, _| {
                Box::pin(async { Err(PropertiesErr::DependencyAccessDenied.into()) })
            });
        let service =
            PropertiesServiceImpl::new(repo, Some(permissions), None::<MockNotificationService>);
        let result = service
            .handle_task_relationship_property(&task_edit(&user), key, None)
            .await;
        if key == SystemPropertyKey::DEPENDS_ON_UUID {
            assert!(matches!(result, Err(PropertiesErr::DependencyContended)));
        } else {
            assert!(matches!(result, Err(PropertiesErr::DependencyAccessDenied)));
        }
    }
}

#[tokio::test]
async fn dependency_self_and_invalid_references_are_rejected_without_writes() {
    let user = MacroUserIdStr::parse_from_str("macro|assigner@example.com").unwrap();
    let service = PropertiesServiceImpl::new(
        MockPropertiesRepo::new(),
        None::<MockPermissionService>,
        None::<MockNotificationService>,
    );
    for reference in [
        EntityReference::new(Uuid::from_u128(1).to_string(), EntityType::Task),
        EntityReference::new("not-a-uuid", EntityType::Task),
        EntityReference::new(Uuid::from_u128(2).to_string(), EntityType::Document),
    ] {
        let expected_self = reference.entity_id == Uuid::from_u128(1).to_string();
        let result = service
            .handle_task_relationship_property(
                &task_edit(&user),
                SystemPropertyKey::DEPENDS_ON_UUID,
                Some(SetPropertyValue::MultiEntityReference {
                    references: vec![reference],
                }),
            )
            .await;
        if expected_self {
            assert!(matches!(
                result,
                Err(PropertiesErr::DependencySelfReference)
            ));
        } else {
            assert!(matches!(result, Err(PropertiesErr::Validation(_))));
        }
    }
}

#[tokio::test]
async fn changed_dependency_endpoints_require_direction_specific_access() {
    let user = MacroUserIdStr::parse_from_str("macro|assigner@example.com").unwrap();
    let retained = Uuid::from_u128(2);
    let changed = Uuid::from_u128(3);
    for key in [
        SystemPropertyKey::DEPENDS_ON_UUID,
        SystemPropertyKey::BLOCKING_UUID,
    ] {
        for adding in [true, false] {
            if !adding && key == SystemPropertyKey::DEPENDS_ON_UUID {
                continue;
            }
            let current = if adding {
                vec![retained]
            } else {
                vec![retained, changed]
            };
            let desired = if adding {
                vec![retained, changed]
            } else {
                vec![retained]
            };
            let mut repo = MockPropertiesRepo::new();
            repo.expect_task_dependency_targets()
                .once()
                .return_once(|_, _| Box::pin(async move { Ok(current) }));
            if adding {
                repo.expect_existing_task_dependency_targets()
                    .once()
                    .withf(move |ids| ids == [changed])
                    .returning(|ids| Box::pin(std::future::ready(Ok(ids.to_vec()))));
            }
            repo.expect_link_task_dependencies().never();
            let mut permissions = MockPermissionService::new();
            permissions
                .expect_mint_document_edit_receipts()
                .times(usize::from(key == SystemPropertyKey::BLOCKING_UUID))
                .withf(move |_, ids| ids == [changed])
                .returning(|_, _| {
                    Box::pin(async { Err(PropertiesErr::DependencyAccessDenied.into()) })
                });
            permissions
                .expect_mint_document_view_receipts()
                .times(usize::from(
                    key == SystemPropertyKey::DEPENDS_ON_UUID && adding,
                ))
                .withf(move |_, ids| ids == [changed])
                .returning(|_, _| {
                    Box::pin(async { Err(PropertiesErr::DependencyAccessDenied.into()) })
                });
            let service = PropertiesServiceImpl::new(
                repo,
                Some(permissions),
                None::<MockNotificationService>,
            );
            assert!(matches!(
                service
                    .handle_task_relationship_property(
                        &task_edit(&user),
                        key,
                        Some(SetPropertyValue::MultiEntityReference {
                            references: desired
                                .iter()
                                .map(|id| EntityReference::new(id.to_string(), EntityType::Task))
                                .collect(),
                        }),
                    )
                    .await,
                Err(PropertiesErr::DependencyAccessDenied)
            ));
        }
    }
}

#[tokio::test]
async fn retained_inaccessible_dependencies_do_not_prevent_unrelated_edits() {
    let user = MacroUserIdStr::parse_from_str("macro|assigner@example.com").unwrap();
    let retained = Uuid::from_u128(2);
    let removed = Uuid::from_u128(3);
    let added = Uuid::from_u128(4);
    for key in [
        SystemPropertyKey::DEPENDS_ON_UUID,
        SystemPropertyKey::BLOCKING_UUID,
    ] {
        let mut repo = MockPropertiesRepo::new();
        repo.expect_task_dependency_targets()
            .once()
            .returning(move |_, _| Box::pin(async move { Ok(vec![retained, removed]) }));
        repo.expect_existing_task_dependency_targets()
            .returning(|ids| Box::pin(std::future::ready(Ok(ids.to_vec()))));
        repo.expect_link_task_dependencies()
            .once()
            .withf(move |_, property, expected, desired| {
                *property == key
                    && expected == &[retained, removed]
                    && desired.len() == 2
                    && desired.contains(&retained)
                    && desired.contains(&added)
            })
            .returning(move |task, _, _, _| {
                Box::pin(async move {
                    Ok(TaskDependencyLinkOutcome::Updated(
                        crate::model::EntityPropertyMutationSnapshot {
                            value: None,
                            previous_value: None,
                            property: properties_types::service::entity_property::EntityProperty {
                                id: Uuid::now_v7(),
                                entity_id: task.to_string(),
                                entity_type: EntityType::Task,
                                property_definition_id: key,
                                created_at: chrono::Utc::now(),
                                updated_at: chrono::Utc::now(),
                            },
                        },
                        vec![],
                    ))
                })
            });
        let mut permissions = MockPermissionService::new();
        permissions
            .expect_mint_document_edit_receipts()
            .times(usize::from(key == SystemPropertyKey::BLOCKING_UUID))
            .withf(move |actual_user, ids| {
                actual_user.as_ref() == "macro|assigner@example.com"
                    && ids.len() == 2
                    && ids.contains(&removed)
                    && ids.contains(&added)
            })
            .returning(|user, ids| {
                let receipts = ids
                    .iter()
                    .map(|id| {
                        EditReceipt::dangerously_assert_authenticated_user(
                            user.clone().into_owned(),
                            &id.to_string(),
                            entity_access_core::models::EntityType::Document,
                        )
                    })
                    .collect();
                Box::pin(async move { Ok(receipts) })
            });
        permissions
            .expect_mint_document_view_receipts()
            .times(usize::from(key == SystemPropertyKey::DEPENDS_ON_UUID))
            .withf(move |_, ids| ids == [added])
            .returning(|user, ids| {
                let receipts = ids
                    .iter()
                    .map(|id| {
                        crate::model::ViewReceipt::dangerously_assert_authenticated_user(
                            user.clone().into_owned(),
                            &id.to_string(),
                            entity_access_core::models::EntityType::Document,
                        )
                    })
                    .collect();
                Box::pin(async move { Ok(receipts) })
            });
        let service =
            PropertiesServiceImpl::new(repo, Some(permissions), None::<MockNotificationService>);
        let result = service
            .handle_task_relationship_property(
                &task_edit(&user),
                key,
                Some(SetPropertyValue::MultiEntityReference {
                    references: vec![
                        EntityReference::new(retained.to_string(), EntityType::Task),
                        EntityReference::new(added.to_string(), EntityType::Task),
                    ],
                }),
            )
            .await
            .unwrap();
        assert!(
            matches!(result.previous_value, Some(PropertyValue::EntityRef(refs)) if refs.len() == 2)
        );
    }
}

#[tokio::test]
async fn changed_dependency_snapshot_rejects_write() {
    let user = MacroUserIdStr::parse_from_str("macro|assigner@example.com").unwrap();
    for cycle in [false, true] {
        let mut repo = MockPropertiesRepo::new();
        repo.expect_task_dependency_targets()
            .once()
            .returning(|_, _| Box::pin(async { Ok(vec![]) }));
        repo.expect_link_task_dependencies()
            .once()
            .withf(|_, key, expected, desired| {
                *key == SystemPropertyKey::DEPENDS_ON_UUID
                    && expected.is_empty()
                    && desired.is_empty()
            })
            .returning(move |_, _, _, _| {
                Box::pin(async move {
                    Ok(if cycle {
                        TaskDependencyLinkOutcome::Cycle
                    } else {
                        TaskDependencyLinkOutcome::Stale
                    })
                })
            });
        let service = PropertiesServiceImpl::new(
            repo,
            None::<MockPermissionService>,
            None::<MockNotificationService>,
        );
        let result = service
            .handle_task_relationship_property(
                &task_edit(&user),
                SystemPropertyKey::DEPENDS_ON_UUID,
                None,
            )
            .await;
        if cycle {
            assert!(matches!(result, Err(PropertiesErr::DependencyCycle)));
        } else {
            assert!(matches!(result, Err(PropertiesErr::DependencyContended)));
        }
    }
}

#[tokio::test]
async fn nonexistent_legacy_desired_id_is_dropped_before_authorization() {
    let user = MacroUserIdStr::parse_from_str("macro|assigner@example.com").unwrap();
    let missing = Uuid::from_u128(2);
    let mut repo = MockPropertiesRepo::new();
    repo.expect_task_dependency_targets()
        .returning(|_, _| Box::pin(async { Ok(vec![]) }));
    repo.expect_existing_task_dependency_targets()
        .once()
        .withf(move |ids| ids == [missing])
        .returning(|_| Box::pin(async { Ok(vec![]) }));
    repo.expect_link_task_dependencies()
        .once()
        .withf(|_, _, before, after| before.is_empty() && after.is_empty())
        .returning(|_, _, _, _| Box::pin(async { Ok(TaskDependencyLinkOutcome::Stale) }));
    let mut permissions = MockPermissionService::new();
    permissions.expect_mint_document_view_receipts().never();
    let service =
        PropertiesServiceImpl::new(repo, Some(permissions), None::<MockNotificationService>);
    let result = service
        .handle_task_relationship_property(
            &task_edit(&user),
            SystemPropertyKey::DEPENDS_ON_UUID,
            assignment(vec![EntityReference::new(
                missing.to_string(),
                EntityType::Task,
            )]),
        )
        .await;
    assert!(matches!(result, Err(PropertiesErr::DependencyContended)));
}

#[tokio::test]
async fn dependency_permission_fault_is_not_a_denial() {
    let user = MacroUserIdStr::parse_from_str("macro|assigner@example.com").unwrap();
    let blocker = Uuid::from_u128(2);
    let mut repo = MockPropertiesRepo::new();
    repo.expect_task_dependency_targets()
        .returning(|_, _| Box::pin(async { Ok(vec![]) }));
    repo.expect_existing_task_dependency_targets()
        .returning(|ids| Box::pin(std::future::ready(Ok(ids.to_vec()))));
    repo.expect_link_task_dependencies().never();
    let mut permissions = MockPermissionService::new();
    permissions
        .expect_mint_document_view_receipts()
        .returning(|_, _| {
            Box::pin(async { Err(anyhow::anyhow!("permission storage unavailable")) })
        });
    let service =
        PropertiesServiceImpl::new(repo, Some(permissions), None::<MockNotificationService>);
    let result = service
        .handle_task_relationship_property(
            &task_edit(&user),
            SystemPropertyKey::DEPENDS_ON_UUID,
            assignment(vec![EntityReference::new(
                blocker.to_string(),
                EntityType::Task,
            )]),
        )
        .await;
    assert!(matches!(result, Err(PropertiesErr::Repo(_))));
}

#[tokio::test]
async fn oversized_dependency_snapshot_can_clear_without_hidden_blocker_view() {
    let user = MacroUserIdStr::parse_from_str("macro|assigner@example.com").unwrap();
    for key in [
        SystemPropertyKey::DEPENDS_ON_UUID,
        SystemPropertyKey::BLOCKING_UUID,
    ] {
        let endpoints = (2..1003).map(Uuid::from_u128).collect::<Vec<_>>();
        let expected = endpoints.clone();
        let mut repo = MockPropertiesRepo::new();
        repo.expect_task_dependency_targets()
            .once()
            .return_once(|_, _| Box::pin(async move { Ok(endpoints) }));
        repo.expect_link_task_dependencies()
            .once()
            .withf(move |_, property, snapshot, desired| {
                *property == key && *snapshot == expected && desired.is_empty()
            })
            .returning(move |task, _, _, _| {
                Box::pin(async move {
                    Ok(TaskDependencyLinkOutcome::Updated(
                        crate::model::EntityPropertyMutationSnapshot {
                            value: None,
                            previous_value: None,
                            property: properties_types::service::entity_property::EntityProperty {
                                id: Uuid::now_v7(),
                                entity_id: task.to_string(),
                                entity_type: EntityType::Task,
                                property_definition_id: key,
                                created_at: chrono::Utc::now(),
                                updated_at: chrono::Utc::now(),
                            },
                        },
                        vec![],
                    ))
                })
            });
        let mut permissions = MockPermissionService::new();
        permissions
            .expect_mint_document_edit_receipts()
            .times(usize::from(key == SystemPropertyKey::BLOCKING_UUID))
            .withf(|_, ids| {
                ids.len() == 1001
                    && ids
                        .iter()
                        .copied()
                        .collect::<std::collections::HashSet<_>>()
                        .len()
                        == 1001
            })
            .returning(|user, ids| {
                let receipts = ids
                    .iter()
                    .map(|id| {
                        EditReceipt::dangerously_assert_authenticated_user(
                            user.clone().into_owned(),
                            &id.to_string(),
                            entity_access_core::models::EntityType::Document,
                        )
                    })
                    .collect();
                Box::pin(async move { Ok(receipts) })
            });
        permissions
            .expect_mint_document_view_receipts()
            .times(0)
            .withf(|_, ids| {
                ids.len() == 1001
                    && ids
                        .iter()
                        .copied()
                        .collect::<std::collections::HashSet<_>>()
                        .len()
                        == 1001
            })
            .returning(|user, ids| {
                let receipts = ids
                    .iter()
                    .map(|id| {
                        crate::model::ViewReceipt::dangerously_assert_authenticated_user(
                            user.clone().into_owned(),
                            &id.to_string(),
                            entity_access_core::models::EntityType::Document,
                        )
                    })
                    .collect();
                Box::pin(async move { Ok(receipts) })
            });
        let service =
            PropertiesServiceImpl::new(repo, Some(permissions), None::<MockNotificationService>);
        let result = service
            .handle_task_relationship_property(&task_edit(&user), key, None)
            .await
            .unwrap();
        assert!(
            matches!(result.previous_value, Some(PropertyValue::EntityRef(refs)) if refs.len() == 1001)
        );
    }
}

#[tokio::test]
async fn blocked_by_a_view_only_task_succeeds() {
    let user = MacroUserIdStr::parse_from_str("macro|editor@example.com").unwrap();
    let blocker = Uuid::from_u128(2);
    let mut repo = MockPropertiesRepo::new();
    repo.expect_task_dependency_targets()
        .returning(|_, _| Box::pin(async { Ok(vec![]) }));
    repo.expect_existing_task_dependency_targets()
        .returning(|ids| Box::pin(std::future::ready(Ok(ids.to_vec()))));
    repo.expect_link_task_dependencies()
        .returning(|task, key, _, desired| {
            Box::pin(async move {
                Ok(TaskDependencyLinkOutcome::Updated(
                    crate::model::EntityPropertyMutationSnapshot {
                        property: properties_types::service::entity_property::EntityProperty {
                            id: Uuid::from_u128(9),
                            entity_id: task.to_string(),
                            entity_type: EntityType::Task,
                            property_definition_id: key,
                            created_at: chrono::Utc::now(),
                            updated_at: chrono::Utc::now(),
                        },
                        value: Some(PropertyValue::EntityRef(
                            desired
                                .iter()
                                .map(|id| EntityReference::new(id.to_string(), EntityType::Task))
                                .collect(),
                        )),
                        previous_value: None,
                    },
                    vec![],
                ))
            })
        });
    let mut permissions = MockPermissionService::new();
    permissions
        .expect_mint_document_edit_receipts()
        .returning(|_, _| Box::pin(async { Err(PropertiesErr::DependencyAccessDenied.into()) }));
    permissions
        .expect_mint_document_view_receipts()
        .returning(|user, ids| {
            let receipts = ids
                .iter()
                .map(|id| {
                    crate::model::ViewReceipt::try_new_authenticated_user(
                        user.clone().into_owned(),
                        entity_access_core::models::Entity {
                            entity_id: id.to_string(),
                            entity_type: entity_access_core::models::EntityType::Document,
                        },
                        entity_access_core::models::EntityPermission::AccessLevel {
                            access_level: entity_access_core::models::AccessLevel::View,
                        },
                    )
                    .unwrap()
                })
                .collect();
            Box::pin(async move { Ok(receipts) })
        });
    let service =
        PropertiesServiceImpl::new(repo, Some(permissions), None::<MockNotificationService>);
    let result = service
        .handle_task_relationship_property(
            &task_edit(&user),
            SystemPropertyKey::DEPENDS_ON_UUID,
            assignment(vec![EntityReference::new(
                blocker.to_string(),
                EntityType::Task,
            )]),
        )
        .await;
    assert!(
        result.is_ok(),
        "view access must permit the relationship write: {result:?}"
    );
}

#[tokio::test]
async fn blocking_a_view_only_task_is_refused_before_writing() {
    let user = MacroUserIdStr::parse_from_str("macro|editor@example.com").unwrap();
    let dependent = Uuid::from_u128(2);
    let mut repo = MockPropertiesRepo::new();
    repo.expect_task_dependency_targets()
        .returning(|_, _| Box::pin(async { Ok(vec![]) }));
    repo.expect_existing_task_dependency_targets()
        .returning(|ids| Box::pin(std::future::ready(Ok(ids.to_vec()))));
    repo.expect_link_task_dependencies().never();
    let mut permissions = MockPermissionService::new();
    permissions.expect_mint_document_view_receipts().never();
    permissions
        .expect_mint_document_edit_receipts()
        .returning(|_, _| Box::pin(async { Err(PropertiesErr::DependencyAccessDenied.into()) }));
    let service =
        PropertiesServiceImpl::new(repo, Some(permissions), None::<MockNotificationService>);
    let result = service
        .handle_task_relationship_property(
            &task_edit(&user),
            SystemPropertyKey::BLOCKING_UUID,
            assignment(vec![EntityReference::new(
                dependent.to_string(),
                EntityType::Task,
            )]),
        )
        .await;
    assert!(matches!(result, Err(PropertiesErr::DependencyAccessDenied)));
}

#[tokio::test]
async fn dependency_endpoint_checks_preserve_internal_bypass() {
    let service = PropertiesServiceImpl::new(
        MockPropertiesRepo::new(),
        None::<MockPermissionService>,
        None::<MockNotificationService>,
    );
    let access = ViewReceipt::dangerously_assert_internal_user(
        &Uuid::from_u128(1).to_string(),
        entity_access_core::models::EntityType::Document,
    );
    let endpoints = [Uuid::from_u128(2)];
    service
        .check_referenced_task_view_access(&access, &endpoints)
        .await
        .unwrap();
    service
        .check_referenced_task_edit_access(&access, &endpoints)
        .await
        .unwrap();
}

#[tokio::test]
async fn dependency_endpoint_checks_use_the_bots_acting_user() {
    let user = MacroUserIdStr::parse_from_str("macro|editor@example.com").unwrap();
    let dependent = Uuid::from_u128(2);
    let mut permissions = MockPermissionService::new();
    permissions
        .expect_mint_document_view_receipts()
        .once()
        .withf(move |user, ids| user.as_ref() == "macro|editor@example.com" && ids == [dependent])
        .returning(|_, _| Box::pin(async { Ok(vec![]) }));
    permissions
        .expect_mint_document_edit_receipts()
        .once()
        .withf(move |user, ids| user.as_ref() == "macro|editor@example.com" && ids == [dependent])
        .returning(|_, _| Box::pin(async { Ok(vec![]) }));
    let service = PropertiesServiceImpl::new(
        MockPropertiesRepo::new(),
        Some(permissions),
        None::<MockNotificationService>,
    );
    let access = ViewReceipt::dangerously_assert_bot(
        bot_id::BotId::new_from_uuid(Uuid::from_u128(3)).into_storage_id(),
        entity_access_core::models::BotReceiptScope::User { acting_user: user },
        &Uuid::from_u128(1).to_string(),
        entity_access_core::models::EntityType::Document,
    );
    service
        .check_referenced_task_view_access(&access, &[dependent])
        .await
        .unwrap();
    service
        .check_referenced_task_edit_access(&access, &[dependent])
        .await
        .unwrap();
}

#[tokio::test]
async fn blocked_by_delta_removes_hidden_blocker_without_view_and_preserves_authored_ids() {
    let user = MacroUserIdStr::parse_from_str("macro|editor@example.com").unwrap();
    let hidden = Uuid::from_u128(2);
    let added = Uuid::from_u128(3);
    let mut repo = MockPropertiesRepo::new();
    repo.expect_existing_task_dependency_targets()
        .withf(move |ids| ids == [added])
        .returning(|ids| Box::pin(std::future::ready(Ok(ids.to_vec()))));
    repo.expect_apply_task_dependency_delta()
        .once()
        .withf(move |task, key, delta| {
            *task == Uuid::from_u128(1)
                && *key == SystemPropertyKey::DEPENDS_ON_UUID
                && delta.add_ids == [added]
                && delta.remove_ids == [hidden]
        })
        .returning(|_, _, _| Box::pin(async { Ok(TaskDependencyLinkOutcome::Stale) }));
    let mut permissions = MockPermissionService::new();
    permissions
        .expect_mint_document_view_receipts()
        .once()
        .withf(move |caller, ids| caller == &user && ids == [added])
        .returning(|_, _| Box::pin(async { Ok(vec![]) }));
    permissions.expect_mint_document_edit_receipts().never();
    let service =
        PropertiesServiceImpl::new(repo, Some(permissions), None::<MockNotificationService>);
    let user = MacroUserIdStr::parse_from_str("macro|editor@example.com").unwrap();
    let err = service
        .handle_task_dependency_delta(
            TaskDependencyWrite::BlockedBy(&task_edit(&user)),
            crate::model::TaskDependencyDelta {
                add_ids: vec![added],
                remove_ids: vec![hidden],
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(err, PropertiesErr::DependencyContended));
}

#[tokio::test]
async fn blocking_delta_requires_dependent_edit_and_preserves_typed_denial() {
    let dependent = Uuid::from_u128(2);
    let user = MacroUserIdStr::parse_from_str("macro|editor@example.com").unwrap();
    let mut repo = MockPropertiesRepo::new();
    repo.expect_existing_task_dependency_targets()
        .returning(|_| Box::pin(async { Ok(vec![]) }));
    repo.expect_apply_task_dependency_delta().never();
    let mut permissions = MockPermissionService::new();
    permissions.expect_mint_document_view_receipts().never();
    permissions
        .expect_mint_document_edit_receipts()
        .once()
        .withf(move |caller, ids| caller == &user && ids == [dependent])
        .returning(|_, _| Box::pin(async { Err(PropertiesErr::DependencyAccessDenied.into()) }));
    let service =
        PropertiesServiceImpl::new(repo, Some(permissions), None::<MockNotificationService>);
    let user = MacroUserIdStr::parse_from_str("macro|editor@example.com").unwrap();
    let view = ViewReceipt::dangerously_assert_authenticated_user(
        user,
        &Uuid::from_u128(1).to_string(),
        entity_access_core::models::EntityType::Document,
    );
    let err = service
        .handle_task_dependency_delta(
            TaskDependencyWrite::Blocking(&view),
            crate::model::TaskDependencyDelta {
                add_ids: vec![],
                remove_ids: vec![dependent],
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(err, PropertiesErr::DependencyAccessDenied));
}

#[test]
fn category_noop_retains_the_precise_custom_option() {
    use properties_types::shared::status::StatusCategory;
    let selected = Uuid::from_u128(99);
    let default = Uuid::from_u128(4);
    let statuses = [
        (selected, StatusCategory::Completed),
        (default, StatusCategory::Completed),
    ];
    assert_eq!(
        resolve_status_transition(
            Some(selected),
            StatusCategory::Completed,
            None,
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
            None,
            &statuses,
            &[(StatusCategory::Completed, selected)],
        )
        .unwrap(),
        Some(selected)
    );
    let progress = StatusOption::InProgress.uuid();
    let review = StatusOption::InReview.uuid();
    let statuses = [
        (progress, StatusCategory::Started),
        (review, StatusCategory::Started),
    ];
    let defaults = [(StatusCategory::Started, progress)];
    assert_eq!(
        resolve_status_transition(
            Some(progress),
            StatusCategory::Started,
            Some(review),
            &statuses,
            &defaults
        )
        .unwrap(),
        Some(review)
    );
    assert_eq!(
        resolve_status_transition(
            Some(review),
            StatusCategory::Started,
            Some(review),
            &statuses,
            &defaults
        )
        .unwrap(),
        None
    );
    assert_eq!(
        resolve_status_transition(
            None,
            StatusCategory::Started,
            Some(review),
            &[(progress, StatusCategory::Started)],
            &defaults
        )
        .unwrap(),
        Some(progress)
    );
}

#[test]
fn categories_without_a_valid_default_are_unavailable() {
    use properties_types::shared::status::StatusCategory;
    let started = Uuid::from_u128(2);
    assert!(matches!(
        resolve_status_transition(
            None,
            StatusCategory::Canceled,
            None,
            &[(started, StatusCategory::Started)],
            &[(StatusCategory::Canceled, started)],
        ),
        Err(PropertiesErr::StatusActionUnavailable)
    ));
}

#[test]
fn duplicate_keeps_the_canceled_default_and_its_existing_selection() {
    let statuses: Vec<_> = StatusOption::ALL
        .iter()
        .map(|status| (status.uuid(), status.category()))
        .collect();
    let defaults: Vec<_> = StatusOption::ALL
        .iter()
        .map(|status| (status.category(), status.uuid()))
        .collect();
    assert_eq!(
        resolve_status_transition(
            Some(StatusOption::IN_PROGRESS_UUID),
            StatusCategory::Canceled,
            None,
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
            None,
            &statuses,
            &defaults
        )
        .unwrap(),
        None
    );
}

fn backlog_write_repo(expect_write: bool) -> MockPropertiesRepo {
    use document_sub_type::DocumentSubType;
    use properties_types::service::property_definition::PropertyDefinition;
    use properties_types::{DataType, PropertyOwner};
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
                Ok(crate::model::EntityPropertyMutationSnapshot {
                    property,
                    value,
                    previous_value: None,
                })
            })
        });
    repo
}

#[tokio::test]
async fn generic_status_write_accepts_backlog_and_duplicate() {
    for option_id in [StatusOption::BACKLOG_UUID, StatusOption::DUPLICATE_UUID] {
        let service = PropertiesServiceImpl::new(
            backlog_write_repo(true),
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
            .await
            .unwrap();
        assert_eq!(
            result.value,
            Some(PropertyValue::SelectOption(vec![option_id]))
        );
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
