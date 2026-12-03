use super::*;
use crate::domain::models::MAX_OUTSIDE_TEAM_PEOPLE;
use crate::domain::ports::OutsideTeamPeopleLookup;

const TASK_ID: &str = "0199b1f2-3e22-75b2-97eb-d9c6b91acc01";

fn edit_receipt(
    auth: EntityAccessAuth,
    entity_id: &str,
    entity_type: EntityType,
) -> EntityAccessReceipt<EditAccessLevel> {
    EntityAccessReceipt {
        auth,
        entity: Entity {
            entity_id: entity_id.to_owned(),
            entity_type,
        },
        entity_permission: EntityPermission::AccessLevel {
            access_level: AccessLevel::Edit,
        },
        _marker: PhantomData,
    }
}

fn outsider() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|freelancer@example.com".to_string()).unwrap()
}

#[tokio::test]
async fn a_task_or_project_lists_the_repository_people() {
    let repo = MockRepo::new();
    *repo.outside_team_people.lock().await = vec![outsider()];
    let calls = repo.outside_team_people_calls.clone();
    let service = EntityAccessServiceImpl::new(repo);

    for entity_type in [EntityType::Document, EntityType::Initiative] {
        let receipt = edit_receipt(
            EntityAccessAuth::Authenticated(test_user_id()),
            TASK_ID,
            entity_type,
        );
        let people = service.get_outside_team_people(&receipt).await.unwrap();
        assert_eq!(people, vec![outsider()]);
    }

    let id = Uuid::parse_str(TASK_ID).unwrap();
    assert_eq!(
        *calls.lock().await,
        vec![
            (id, EntityType::Document, MAX_OUTSIDE_TEAM_PEOPLE),
            (id, EntityType::Initiative, MAX_OUTSIDE_TEAM_PEOPLE),
        ]
    );
}

#[tokio::test]
async fn other_kinds_are_a_bad_request() {
    let repo = MockRepo::new();
    let calls = repo.outside_team_people_calls.clone();
    let service = EntityAccessServiceImpl::new(repo);
    let receipt = edit_receipt(
        EntityAccessAuth::Authenticated(test_user_id()),
        TASK_ID,
        EntityType::Chat,
    );

    let result = service.get_outside_team_people(&receipt).await;

    assert!(matches!(result, Err(AccessError::BadRequest(_))));
    assert!(calls.lock().await.is_empty());
}

#[tokio::test]
async fn only_a_signed_in_user_is_answered() {
    let repo = MockRepo::new();
    let calls = repo.outside_team_people_calls.clone();
    let service = EntityAccessServiceImpl::new(repo);

    for auth in [
        EntityAccessAuth::Internal,
        EntityAccessAuth::Unauthenticated,
    ] {
        let receipt = edit_receipt(auth, TASK_ID, EntityType::Document);
        let result = service.get_outside_team_people(&receipt).await;
        assert!(matches!(result, Err(AccessError::Unauthorized)));
    }
    assert!(calls.lock().await.is_empty());
}

#[tokio::test]
async fn an_id_that_is_not_a_uuid_lists_no_one() {
    let repo = MockRepo::new();
    *repo.outside_team_people.lock().await = vec![outsider()];
    let calls = repo.outside_team_people_calls.clone();
    let service = EntityAccessServiceImpl::new(repo);
    let receipt = edit_receipt(
        EntityAccessAuth::Authenticated(test_user_id()),
        "doc-1",
        EntityType::Document,
    );

    let people = service.get_outside_team_people(&receipt).await.unwrap();

    assert!(people.is_empty());
    assert!(calls.lock().await.is_empty());
}
