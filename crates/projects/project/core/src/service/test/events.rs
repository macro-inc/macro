use super::*;
use crate::events::{InitiativeEventPublisher, InitiativeMacroEvent, InitiativeTopicEvent};
use macro_event_broker_core::MacroEvent;
use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
};

#[derive(Default)]
pub(super) struct Events(pub(super) Mutex<Vec<InitiativeTopicEvent>>);

#[cfg(feature = "toolset")]
#[tokio::test]
async fn attributed_creation_preserves_the_bot_and_delegating_owner() {
    let mut repo = MockInitiativeRepo::new();
    repo.expect_get_team_default_link_share()
        .return_once(|_| Box::pin(async { Ok(None) }));
    repo.expect_create()
        .return_once(|_, _, _| Box::pin(async { Ok(detail(Vec::new())) }));
    let events = Arc::new(Events::default());
    let attribution = activity_core::Attribution::delegated(
        activity_core::Actor::new_from_bot(bot_id::MACRO_AI_BOT_ID),
        user(OWNER),
    );
    service(repo)
        .with_event_publisher(events.clone())
        .create_attributed(
            &user(OWNER),
            CreateInitiativeRequest {
                name: "Launch".into(),
                ..Default::default()
            },
            attribution.clone(),
        )
        .await
        .unwrap();
    let recorded = events.0.lock().unwrap();
    let [InitiativeTopicEvent::Created(change)] = recorded.as_slice() else {
        panic!("one attributed creation")
    };
    assert_eq!(change.attribution, Some(attribution.into()));
}

#[cfg(feature = "toolset")]
#[tokio::test]
async fn attributed_creation_rejects_mismatched_owner_before_creating_anything() {
    for attribution in [
        activity_core::Attribution::direct(activity_core::Actor::new_from_user(user(OTHER))),
        activity_core::Attribution::delegated(
            activity_core::Actor::new_from_bot(bot_id::MACRO_AI_BOT_ID),
            user(OTHER),
        ),
        activity_core::Attribution::delegated(
            activity_core::Actor::new_from_user(user(OWNER)),
            user(OWNER),
        ),
    ] {
        let result = service(MockInitiativeRepo::new())
            .create_attributed(
                &user(OWNER),
                CreateInitiativeRequest {
                    name: "Launch".into(),
                    ..Default::default()
                },
                attribution,
            )
            .await;
        assert!(matches!(result, Err(InitiativeError::Unauthorized)));
    }
}

impl InitiativeEventPublisher for Events {
    fn publish(
        &self,
        event: InitiativeMacroEvent,
    ) -> Pin<Box<dyn Future<Output = Result<(), InitiativeError>> + Send + '_>> {
        Box::pin(async move {
            self.0.lock().unwrap().push(event.event().event.clone());
            Ok(())
        })
    }
}

#[tokio::test]
async fn committed_deletion_purges_activity_even_when_description_cleanup_fails() {
    let mut repo = MockInitiativeRepo::new();
    let folder_id = uuid::Uuid::from_u128(0xdead);
    let mut existing = detail(vec![]);
    existing.folder_id = Some(folder_id);
    repo.expect_get_detail()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(existing)) }));
    repo.expect_delete()
        .times(1)
        .return_once(|_| Box::pin(async { Ok(Vec::new()) }));
    let mut surfaces = MockInitiativeDescriptionSurfaces::new();
    surfaces.expect_delete().times(1).return_once(|_| {
        Box::pin(async {
            Err(InitiativeError::Internal(rootcause::report!(
                "storage unavailable"
            )))
        })
    });
    let events = Arc::new(Events::default());
    let result = service_with(repo, surfaces)
        .with_event_publisher(events.clone())
        .delete(owner_receipt())
        .await;
    assert!(result.is_err());
    assert!(matches!(
        events.0.lock().unwrap().as_slice(),
        [InitiativeTopicEvent::Purged { folder_id: Some(fid), .. }] if *fid == folder_id
    ));
}

#[tokio::test]
async fn appearance_validates_and_records_only_changes() {
    let invalid = entity_kind::EntityAppearance {
        icon: Some(entity_kind::AppearanceIcon::Macro {
            name: "unknown-icon".into(),
        }),
        color: None,
    };
    assert!(matches!(
        service(MockInitiativeRepo::new())
            .set_appearance(edit_receipt(), invalid)
            .await,
        Err(InitiativeError::BadRequest(_))
    ));
    for changed in [false, true] {
        let mut repo = MockInitiativeRepo::new();
        repo.expect_set_appearance()
            .times(1)
            .withf(|_, update| update.attribution.is_some())
            .return_once(move |_, _| {
                Box::pin(async move { Ok(changed.then(entity_kind::EntityAppearance::default)) })
            });
        if changed {
            repo.expect_get_detail()
                .times(1)
                .return_once(|_| Box::pin(async { Ok(Some(detail(vec![]))) }));
        }
        let events = Arc::new(Events::default());
        let appearance = entity_kind::EntityAppearance {
            icon: None,
            color: Some(entity_kind::AppearanceColor::Blue),
        };
        assert_eq!(
            service(repo)
                .with_event_publisher(events.clone())
                .set_appearance(edit_receipt(), appearance.clone())
                .await
                .unwrap(),
            appearance
        );
        let recorded = events.0.lock().unwrap();
        assert_eq!(recorded.len(), usize::from(changed));
        if changed {
            assert!(
                matches!(&recorded[0], InitiativeTopicEvent::AppearanceChanged { appearance: saved, .. } if saved.to == Some(appearance))
            );
        }
    }
}

#[tokio::test]
async fn purged_event_carries_the_audience_the_repo_read_before_the_delete() {
    let mut repo = MockInitiativeRepo::new();
    repo.expect_get_detail()
        .times(1)
        .return_once(|_| Box::pin(async { Ok(None) }));
    repo.expect_delete()
        .times(1)
        .return_once(|_| Box::pin(async { Ok(vec![user(OWNER), user(MEMBER)]) }));
    let mut surfaces = MockInitiativeDescriptionSurfaces::new();
    surfaces
        .expect_delete()
        .times(1)
        .return_once(|_| Box::pin(async { Ok(()) }));
    let events = Arc::new(Events::default());

    service_with(repo, surfaces)
        .with_event_publisher(events.clone())
        .delete(owner_receipt())
        .await
        .unwrap();

    let recorded = events.0.lock().unwrap();
    let [
        InitiativeTopicEvent::Purged {
            audience_user_ids, ..
        },
    ] = recorded.as_slice()
    else {
        panic!("one purge event, got {recorded:?}");
    };
    assert_eq!(audience_user_ids, &vec![user(OWNER), user(MEMBER)]);
}

/// A service whose successive audience reads answer `audiences`, publishing to `events`.
fn service_reading_audiences(
    repo: MockInitiativeRepo,
    audiences: Vec<Vec<MacroUserIdStr<'static>>>,
    events: Arc<Events>,
) -> (
    TestService,
    Arc<Mutex<std::collections::VecDeque<Vec<MacroUserIdStr<'static>>>>>,
) {
    let resources = super::reads::FakeResources::default();
    resources.audiences.lock().unwrap().extend(audiences);
    let remaining = resources.audiences.clone();
    let service = InitiativeServiceImpl::new(
        repo,
        MockInitiativeDescriptionSurfaces::new(),
        Arc::new(resources),
    )
    .with_event_publisher(events);
    (service, remaining)
}

fn updated_lost_access(events: &Events) -> Vec<MacroUserIdStr<'static>> {
    let recorded = events.0.lock().unwrap();
    let [InitiativeTopicEvent::Updated(change)] = recorded.as_slice() else {
        panic!("one update, got {recorded:?}")
    };
    change.lost_access.clone()
}

fn link_share_off() -> UpdateSharePermissionRequestV2 {
    UpdateSharePermissionRequestV2 {
        link_share: Some(None),
        link_share_access_level: None,
        team_share_access_level: None,
        channel_share_permissions: None,
    }
}

#[tokio::test]
async fn removing_a_member_names_the_users_it_left_out() {
    let mut repo = MockInitiativeRepo::new();
    repo.expect_get_detail()
        .return_once(|_| Box::pin(async { Ok(Some(detail(vec![user(MEMBER)]))) }));
    repo.expect_update()
        .return_once(|_| Box::pin(async { Ok(detail(Vec::new())) }));
    let events = Arc::new(Events::default());
    // OTHER keeps access another way (say, through the team).
    let (service, remaining) = service_reading_audiences(
        repo,
        vec![
            vec![user(OWNER), user(MEMBER), user(OTHER)],
            vec![user(OWNER), user(OTHER)],
        ],
        events.clone(),
    );

    service
        .update(
            owner_edit_receipt(),
            UpdateInitiativeRequest {
                member_ids: Some(Vec::new()),
                ..Default::default()
            },
        )
        .await
        .expect("updated");

    assert_eq!(updated_lost_access(&events), vec![user(MEMBER)]);
    assert!(
        remaining.lock().unwrap().is_empty(),
        "read before and after"
    );
}

#[tokio::test]
async fn unsharing_names_every_viewer_it_left_out() {
    let mut repo = MockInitiativeRepo::new();
    repo.expect_update()
        .withf(|args| args.share_permission == Some(link_share_off()))
        .return_once(|_| Box::pin(async { Ok(detail(Vec::new())) }));
    let events = Arc::new(Events::default());
    let (service, _) = service_reading_audiences(
        repo,
        vec![
            vec![user(OWNER), user(MEMBER), user(OTHER)],
            vec![user(OWNER)],
        ],
        events.clone(),
    );

    service
        .update(
            owner_edit_receipt(),
            UpdateInitiativeRequest {
                share_permission: Some(link_share_off()),
                ..Default::default()
            },
        )
        .await
        .expect("updated");

    assert_eq!(
        updated_lost_access(&events),
        vec![user(MEMBER), user(OTHER)]
    );
}

#[tokio::test]
async fn a_rename_reads_no_audience_and_names_no_one() {
    let mut repo = MockInitiativeRepo::new();
    repo.expect_update()
        .return_once(|_| Box::pin(async { Ok(detail(vec![user(MEMBER)])) }));
    let events = Arc::new(Events::default());
    let (service, remaining) =
        service_reading_audiences(repo, vec![vec![user(OWNER)]], events.clone());

    service
        .update(
            edit_receipt(),
            UpdateInitiativeRequest {
                name: Some("Renamed".into()),
                ..Default::default()
            },
        )
        .await
        .expect("updated");

    assert!(updated_lost_access(&events).is_empty());
    assert_eq!(remaining.lock().unwrap().len(), 1, "no audience read");
}

#[tokio::test]
async fn an_unreadable_audience_still_saves_and_names_no_one() {
    // The read after the write fails: nobody is named, since anyone in the
    // first read may still have access.
    let mut repo = MockInitiativeRepo::new();
    repo.expect_get_detail()
        .return_once(|_| Box::pin(async { Ok(Some(detail(vec![user(MEMBER)]))) }));
    repo.expect_update()
        .times(1)
        .return_once(|_| Box::pin(async { Ok(detail(Vec::new())) }));
    let events = Arc::new(Events::default());
    let (service, _) =
        service_reading_audiences(repo, vec![vec![user(OWNER), user(MEMBER)]], events.clone());

    service
        .update(
            owner_edit_receipt(),
            UpdateInitiativeRequest {
                member_ids: Some(Vec::new()),
                ..Default::default()
            },
        )
        .await
        .expect("the write does not depend on the audience");

    assert!(updated_lost_access(&events).is_empty());
}
