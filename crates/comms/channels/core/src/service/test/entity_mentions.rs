use super::*;

fn mention_options(id: Uuid, entity_id: &str) -> CreateEntityMentionOptions {
    mention_by(id, entity_id, "macro|owner@example.com")
}

fn mention_by(id: Uuid, entity_id: &str, author: &str) -> CreateEntityMentionOptions {
    CreateEntityMentionOptions {
        id: Some(id),
        source_entity_type: "document".to_string(),
        source_entity_id: "doc-1".to_string(),
        entity_type: "user".to_string(),
        entity_id: entity_id.to_string(),
        user_id: Some(author.to_string()),
    }
}

fn mention_service() -> (
    FakeMutationRepo,
    FakeEvents,
    ChannelServiceImpl<FakeMutationRepo, FakeEvents, FakeReferenceSharing>,
) {
    let repo = FakeMutationRepo::new(Uuid::now_v7(), "macro|owner@example.com");
    let events = FakeEvents::default();
    let svc = mutation_service(
        repo.clone(),
        events.clone(),
        FakeReferenceSharing::default(),
    );
    (repo, events, svc)
}

#[tokio::test]
async fn a_retried_mention_write_returns_the_recorded_mention_once() {
    let (repo, events, svc) = mention_service();
    let id = Uuid::now_v7();

    let first = svc
        .create_entity_mention(mention_options(id, "macro|someone@example.com"))
        .await
        .unwrap();
    let retried = svc
        .create_entity_mention(mention_options(id, "macro|someone@example.com"))
        .await
        .unwrap();

    assert_eq!(first.id, id);
    assert_eq!(retried.id, id);
    assert_eq!(repo.state.lock().unwrap().mentions.len(), 1);
    // Only the write that recorded the mention announces it.
    assert!(matches!(
        events.events.lock().unwrap().as_slice(),
        [ChannelEvent::EntityMentionCreated { mention }] if mention.id == id
    ));
}

#[tokio::test]
async fn a_mention_id_used_for_another_mention_is_refused() {
    let (repo, events, svc) = mention_service();
    let id = Uuid::now_v7();
    svc.create_entity_mention(mention_options(id, "macro|someone@example.com"))
        .await
        .unwrap();

    let other_target = svc
        .create_entity_mention(mention_options(id, "macro|another@example.com"))
        .await
        .unwrap_err();
    let other_author = svc
        .create_entity_mention(mention_by(
            id,
            "macro|someone@example.com",
            "macro|another@example.com",
        ))
        .await
        .unwrap_err();

    assert!(matches!(other_target, ChannelMutationErr::BadRequest(_)));
    assert!(matches!(other_author, ChannelMutationErr::BadRequest(_)));
    let state = repo.state.lock().unwrap();
    assert_eq!(state.mentions.len(), 1);
    assert_eq!(state.mentions[0].entity_id, "macro|someone@example.com");
    assert_eq!(events.events.lock().unwrap().len(), 1);
}
