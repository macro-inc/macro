use super::*;
use crate::{
    models::InitialPropertyValue,
    reads::InitiativePropertySnapshot,
    resources::{InitiativeResources, ResourceFuture},
};
use entity_access_core::models::{Entity, EntityAccessAuth};
use properties_types::api::requests::SetPropertyValue;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

type Recorded = (
    MacroUserIdStr<'static>,
    InitiativeId,
    Vec<InitialPropertyValue>,
);

/// Records the property steps a create takes, and can reject its values.
#[derive(Debug, Default)]
struct RecordingResources {
    steps: Mutex<Vec<&'static str>>,
    values: Mutex<Vec<Recorded>>,
    reject_values: bool,
    stored: HashMap<uuid::Uuid, properties_types::service::property_value::PropertyValue>,
    reject_read: bool,
}

impl InitiativeResources for RecordingResources {
    fn initial_property_values(
        &self,
        _: MacroUserIdStr<'static>,
        _: InitiativeId,
        property_ids: Vec<uuid::Uuid>,
    ) -> ResourceFuture<
        '_,
        HashMap<uuid::Uuid, properties_types::service::property_value::PropertyValue>,
    > {
        self.steps.lock().unwrap().push("verify_initial_properties");
        Box::pin(async move {
            if self.reject_read {
                return Err(InitiativeError::Conflict("read unavailable".into()));
            }
            Ok(self
                .stored
                .iter()
                .filter(|(id, _)| property_ids.contains(id))
                .map(|(id, value)| (*id, value.clone()))
                .collect())
        })
    }
    fn initialize(&self, _id: InitiativeId) -> ResourceFuture<'_, ()> {
        self.steps.lock().unwrap().push("initialize");
        Box::pin(async { Ok(()) })
    }
    fn set_initial_properties(
        &self,
        owner: MacroUserIdStr<'static>,
        id: InitiativeId,
        values: Vec<InitialPropertyValue>,
    ) -> ResourceFuture<'_, ()> {
        self.steps.lock().unwrap().push("set_initial_properties");
        self.values.lock().unwrap().push((owner, id, values));
        Box::pin(async move {
            if self.reject_values {
                Err(InitiativeError::BadRequest("option not found".into()))
            } else {
                Ok(())
            }
        })
    }
    fn purge(&self, _receipt: EntityAccessReceipt<EditAccessLevel>) -> ResourceFuture<'_, ()> {
        panic!("a create never purges through a receipt")
    }
    fn audience(
        &self,
        _id: InitiativeId,
    ) -> ResourceFuture<'_, Vec<macro_user_id::user_id::MacroUserIdStr<'static>>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn project_tasks(&self, _id: InitiativeId) -> ResourceFuture<'_, Vec<String>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn view(
        &self,
        _auth: EntityAccessAuth,
        _entity: Entity,
    ) -> ResourceFuture<'_, Option<EntityAccessReceipt<ViewAccessLevel>>> {
        panic!("a create reads no related entities")
    }
    fn properties(
        &self,
        _receipts: Vec<EntityAccessReceipt<ViewAccessLevel>>,
    ) -> ResourceFuture<'_, HashMap<String, InitiativePropertySnapshot>> {
        panic!("a create reads no property snapshots")
    }
}

fn status(option: u128) -> InitialPropertyValue {
    InitialPropertyValue {
        property_definition_id: uuid::Uuid::from_u128(0xabc),
        value: SetPropertyValue::SelectOption {
            option_id: uuid::Uuid::from_u128(option),
        },
    }
}

fn request(property_values: Vec<InitialPropertyValue>) -> CreateInitiativeRequest {
    CreateInitiativeRequest {
        name: "Launch".into(),
        property_values,
        ..Default::default()
    }
}

/// A repo for a create that reaches the property steps.
fn created_repo() -> MockInitiativeRepo {
    let mut repo = MockInitiativeRepo::new();
    repo.expect_get_team_default_link_share()
        .return_once(|_| Box::pin(async { Ok(None) }));
    repo.expect_create().return_once(|args, _, _| {
        let id = args.id;
        Box::pin(async move {
            Ok(InitiativeDetail {
                id,
                ..detail(Vec::new())
            })
        })
    });
    repo
}

#[tokio::test]
async fn create_sets_initial_values_as_the_owner_once_properties_are_attached() {
    let repo = created_repo();
    let resources = Arc::new(RecordingResources::default());
    let created = InitiativeServiceImpl::new(
        repo,
        MockInitiativeDescriptionSurfaces::new(),
        resources.clone(),
    )
    .create(&user(OWNER), request(vec![status(1)]))
    .await
    .expect("created");

    assert_eq!(
        *resources.steps.lock().unwrap(),
        ["initialize", "set_initial_properties"]
    );
    assert_eq!(
        *resources.values.lock().unwrap(),
        [(user(OWNER), created.id, vec![status(1)])]
    );
}

#[tokio::test]
async fn rejected_initial_values_delete_the_new_project_and_its_description() {
    let mut repo = created_repo();
    repo.expect_delete()
        .times(1)
        .return_once(|_| Box::pin(async { Ok(Vec::new()) }));
    let events = Arc::new(super::events::Events::default());
    let svc = InitiativeServiceImpl::new(
        repo,
        deleting_surfaces(),
        Arc::new(RecordingResources {
            reject_values: true,
            ..Default::default()
        }),
    )
    .with_event_publisher(events.clone());

    let result = svc.create(&user(OWNER), request(vec![status(1)])).await;

    assert!(matches!(result, Err(InitiativeError::BadRequest(_))));
    // Consumers learn the project is gone; it is never announced as created.
    assert!(matches!(
        events.0.lock().unwrap().as_slice(),
        [crate::events::InitiativeTopicEvent::Purged { .. }]
    ));
}

#[tokio::test]
async fn invalid_initial_values_are_rejected_before_anything_is_created() {
    // No expectations: any repo, surface, or property call fails the test.
    let svc = InitiativeServiceImpl::new(
        MockInitiativeRepo::new(),
        MockInitiativeDescriptionSurfaces::new(),
        Arc::new(RecordingResources::default()),
    );

    let duplicate = svc
        .create(&user(OWNER), request(vec![status(1), status(2)]))
        .await;
    assert!(matches!(duplicate, Err(InitiativeError::BadRequest(_))));

    let excessive = svc
        .create(
            &user(OWNER),
            request(
                (0..=32)
                    .map(|index| InitialPropertyValue {
                        property_definition_id: uuid::Uuid::from_u128(index),
                        ..status(1)
                    })
                    .collect(),
            ),
        )
        .await;
    assert!(matches!(excessive, Err(InitiativeError::BadRequest(_))));
}

#[tokio::test]
async fn replay_does_not_acknowledge_a_project_with_missing_initial_values() {
    let mut repo = MockInitiativeRepo::new();
    repo.expect_get_detail()
        .return_once(|_| Box::pin(async { Ok(Some(detail(Vec::new()))) }));
    let resources = Arc::new(RecordingResources::default());
    let service = InitiativeServiceImpl::new(
        repo,
        MockInitiativeDescriptionSurfaces::new(),
        resources.clone(),
    );
    let result = service
        .create_imported(
            &user(OWNER),
            request(vec![status(1)]),
            activity_core::Attribution::direct(activity_core::Actor::new_from_user(user(OWNER))),
            initiative_id(),
            permissions_types::share_permission::InitialLinkShare::EntityDefault,
        )
        .await;
    assert!(matches!(result, Err(InitiativeError::Conflict(_))));
    assert!(resources.values.lock().unwrap().is_empty());
}

#[tokio::test]
async fn replay_recovers_matching_values_without_writing_them_again() {
    use properties_types::service::property_value::PropertyValue;

    for raced in [false, true] {
        let mut repo = MockInitiativeRepo::new();
        if raced {
            repo.expect_get_detail()
                .times(1)
                .return_once(|_| Box::pin(async { Ok(None) }));
            repo.expect_get_team_default_link_share()
                .return_once(|_| Box::pin(async { Ok(None) }));
            repo.expect_create().return_once(|_, _, _| {
                Box::pin(async { Err(InitiativeError::Conflict("already created".into())) })
            });
        }
        repo.expect_get_detail()
            .times(1)
            .return_once(|_| Box::pin(async { Ok(Some(detail(Vec::new()))) }));
        let resources = Arc::new(RecordingResources {
            stored: HashMap::from([(
                status(1).property_definition_id,
                PropertyValue::SelectOption(vec![uuid::Uuid::from_u128(1)]),
            )]),
            ..Default::default()
        });
        let service = InitiativeServiceImpl::new(
            repo,
            MockInitiativeDescriptionSurfaces::new(),
            resources.clone(),
        );
        let result = service
            .create_imported(
                &user(OWNER),
                request(vec![status(1)]),
                activity_core::Attribution::direct(activity_core::Actor::new_from_user(user(
                    OWNER,
                ))),
                initiative_id(),
                permissions_types::share_permission::InitialLinkShare::EntityDefault,
            )
            .await
            .unwrap();
        assert_eq!(result.id, initiative_id());
        assert_eq!(
            *resources.steps.lock().unwrap(),
            ["verify_initial_properties", "initialize"]
        );
        assert!(resources.values.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn replay_rejects_partial_changed_and_unreadable_values_without_mutation() {
    use properties_types::service::property_value::PropertyValue;

    for (stored, reject_read) in [
        (HashMap::new(), false),
        (
            HashMap::from([(
                status(1).property_definition_id,
                PropertyValue::SelectOption(vec![uuid::Uuid::from_u128(2)]),
            )]),
            false,
        ),
        (
            HashMap::from([(
                status(1).property_definition_id,
                PropertyValue::SelectOption(vec![uuid::Uuid::from_u128(1)]),
            )]),
            true,
        ),
    ] {
        let mut repo = MockInitiativeRepo::new();
        repo.expect_get_detail()
            .return_once(|_| Box::pin(async { Ok(Some(detail(Vec::new()))) }));
        let resources = Arc::new(RecordingResources {
            stored,
            reject_read,
            ..Default::default()
        });
        let service = InitiativeServiceImpl::new(
            repo,
            MockInitiativeDescriptionSurfaces::new(),
            resources.clone(),
        );
        let result = service
            .create_imported(
                &user(OWNER),
                request(vec![status(1)]),
                activity_core::Attribution::direct(activity_core::Actor::new_from_user(user(
                    OWNER,
                ))),
                initiative_id(),
                permissions_types::share_permission::InitialLinkShare::EntityDefault,
            )
            .await;
        assert!(result.is_err());
        assert_eq!(
            *resources.steps.lock().unwrap(),
            ["verify_initial_properties"]
        );
        assert!(resources.values.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn replay_validates_properties_and_owner_before_reading_values() {
    let resources = Arc::new(RecordingResources::default());
    let service = InitiativeServiceImpl::new(
        MockInitiativeRepo::new(),
        MockInitiativeDescriptionSurfaces::new(),
        resources.clone(),
    );
    for values in [
        vec![status(1), status(2)],
        (0..33)
            .map(|index| InitialPropertyValue {
                property_definition_id: uuid::Uuid::from_u128(index),
                ..status(1)
            })
            .collect(),
    ] {
        let result = service
            .create_imported(
                &user(OWNER),
                request(values),
                activity_core::Attribution::direct(activity_core::Actor::new_from_user(user(
                    OWNER,
                ))),
                initiative_id(),
                permissions_types::share_permission::InitialLinkShare::EntityDefault,
            )
            .await;
        assert!(matches!(result, Err(InitiativeError::BadRequest(_))));
    }
    let mut repo = MockInitiativeRepo::new();
    repo.expect_get_detail()
        .return_once(|_| Box::pin(async { Ok(Some(detail(Vec::new()))) }));
    let service = InitiativeServiceImpl::new(
        repo,
        MockInitiativeDescriptionSurfaces::new(),
        resources.clone(),
    );
    let result = service
        .create_imported(
            &user(OTHER),
            request(vec![status(1)]),
            activity_core::Attribution::direct(activity_core::Actor::new_from_user(user(OTHER))),
            initiative_id(),
            permissions_types::share_permission::InitialLinkShare::EntityDefault,
        )
        .await;
    assert!(matches!(result, Err(InitiativeError::Unauthorized)));
    assert!(resources.steps.lock().unwrap().is_empty());
}

#[test]
fn replay_value_verification_uses_storage_normalization_and_keeps_date_precision() {
    use super::super::initial_value_matches;
    use properties_types::service::property_value::PropertyValue;

    assert!(initial_value_matches(
        &PropertyValue::SelectOption(vec![uuid::Uuid::from_u128(2), uuid::Uuid::from_u128(1)]),
        &SetPropertyValue::MultiSelectOption {
            option_ids: vec![
                uuid::Uuid::from_u128(1),
                uuid::Uuid::from_u128(2),
                uuid::Uuid::from_u128(1)
            ]
        },
    ));
    assert!(initial_value_matches(
        &PropertyValue::Link(vec![
            "https://example.com/b".into(),
            "https://example.com/a".into()
        ]),
        &SetPropertyValue::MultiLink {
            urls: vec![
                "https://example.com/a".into(),
                "https://example.com/b".into(),
                "https://example.com/a".into()
            ]
        },
    ));
    assert!(!initial_value_matches(
        &PropertyValue::Link(vec!["https://example.com/a".into()]),
        &SetPropertyValue::MultiLink {
            urls: vec![
                "https://example.com/a".into(),
                "https://example.com/b".into()
            ]
        },
    ));
    assert!(!initial_value_matches(
        &PropertyValue::Date(properties_types::shared::DateValue::new(now())),
        &SetPropertyValue::Date {
            value: now(),
            has_time: true,
            time_zone: None,
        },
    ));
}
