use super::*;

#[tokio::test]
async fn channel_owner_can_delete_every_channel_type() {
    for channel_type in [
        ChannelType::Private,
        ChannelType::Public,
        ChannelType::Team,
        ChannelType::DirectMessage,
    ] {
        let channel_id = Uuid::now_v7();
        let repo = FakeMutationRepo::new(channel_id, "macro|owner@example.com");
        repo.state.lock().unwrap().channel_type = channel_type;
        let events = FakeEvents::default();
        let svc = mutation_service(
            repo.clone(),
            events.clone(),
            FakeReferenceSharing::default(),
        );

        svc.delete_channel(sender("macro|owner@example.com"), channel_id)
            .await
            .unwrap();

        assert_eq!(repo.state.lock().unwrap().deleted_channels, [channel_id]);
        assert!(
            matches!(events.events.lock().unwrap().as_slice(), [ChannelEvent::ChannelDeleted { channel_id: id, .. }] if *id == channel_id)
        );
    }
}

#[tokio::test]
async fn deleting_a_channel_names_the_members_who_lose_it() {
    let channel_id = Uuid::now_v7();
    let repo = FakeMutationRepo::new(channel_id, "macro|owner@example.com");
    let members = repo
        .state
        .lock()
        .unwrap()
        .participants
        .iter()
        .map(|participant| participant.user_id.clone())
        .collect::<Vec<_>>();
    assert_eq!(members.len(), 2, "the owner and one member");
    let events = FakeEvents::default();
    let svc = mutation_service(
        repo.clone(),
        events.clone(),
        FakeReferenceSharing::default(),
    );

    svc.delete_channel(sender("macro|owner@example.com"), channel_id)
        .await
        .unwrap();

    let events = events.events.lock().unwrap();
    let [
        ChannelEvent::ChannelDeleted {
            participant_user_ids,
            ..
        },
    ] = events.as_slice()
    else {
        panic!("expected one ChannelDeleted event, got {events:?}");
    };
    assert_eq!(
        participant_user_ids
            .iter()
            .map(|user_id| user_id.as_ref().to_string())
            .collect::<Vec<_>>(),
        members
    );
}

#[tokio::test]
async fn channel_deleted_event_skips_bot_participants() {
    let channel_id = Uuid::now_v7();
    let repo = FakeMutationRepo::new(channel_id, "macro|owner@example.com");
    let participant = |user_id: &str, role| ChannelParticipant {
        channel_id,
        user_id: user_id.to_string(),
        role,
        joined_at: Utc::now(),
        left_at: None,
    };
    repo.state.lock().unwrap().participants = vec![
        participant("macro|owner@example.com", ParticipantRole::Owner),
        participant("macro|member@example.com", ParticipantRole::Member),
        participant(
            "bot|00000000-0000-0000-0000-000000000001",
            ParticipantRole::Member,
        ),
    ];
    let events = FakeEvents::default();
    let svc = mutation_service(
        repo.clone(),
        events.clone(),
        FakeReferenceSharing::default(),
    );

    svc.delete_channel(sender("macro|owner@example.com"), channel_id)
        .await
        .unwrap();

    let events = events.events.lock().unwrap();
    let [
        ChannelEvent::ChannelDeleted {
            participant_user_ids,
            ..
        },
    ] = events.as_slice()
    else {
        panic!("expected one channel deleted event, got {events:?}");
    };
    assert_eq!(
        participant_user_ids
            .iter()
            .map(|id| id.as_ref())
            .collect::<Vec<_>>(),
        ["macro|owner@example.com", "macro|member@example.com"],
        "user participants only; bots are not routing targets"
    );
}

#[tokio::test]
async fn only_admins_of_the_channels_own_team_can_delete_without_ownership() {
    let channel_team = Uuid::now_v7();
    let other_team = Uuid::now_v7();
    let actor = "macro|member@example.com";
    for (channel_type, team_id, role_team, role, allowed) in [
        (
            ChannelType::Team,
            Some(channel_team),
            channel_team,
            TeamRole::Admin,
            true,
        ),
        (
            ChannelType::Team,
            Some(channel_team),
            channel_team,
            TeamRole::Owner,
            true,
        ),
        (
            ChannelType::Team,
            Some(channel_team),
            channel_team,
            TeamRole::Member,
            false,
        ),
        (
            ChannelType::Team,
            Some(channel_team),
            other_team,
            TeamRole::Admin,
            false,
        ),
        (
            ChannelType::Team,
            Some(channel_team),
            other_team,
            TeamRole::Owner,
            false,
        ),
        (
            ChannelType::Team,
            None,
            channel_team,
            TeamRole::Admin,
            false,
        ),
        (
            ChannelType::Private,
            None,
            channel_team,
            TeamRole::Admin,
            false,
        ),
        (
            ChannelType::Public,
            None,
            channel_team,
            TeamRole::Owner,
            false,
        ),
        (
            ChannelType::DirectMessage,
            None,
            channel_team,
            TeamRole::Owner,
            false,
        ),
    ] {
        let channel_id = Uuid::now_v7();
        let repo = FakeMutationRepo::new(channel_id, "macro|owner@example.com");
        {
            let mut state = repo.state.lock().unwrap();
            state.channel_type = channel_type;
            state.participants[1].user_id = actor.to_string();
            state.channel_team_id = team_id;
            state
                .team_roles
                .insert((actor.to_string(), role_team), role);
        }
        let events = FakeEvents::default();
        let svc = mutation_service(
            repo.clone(),
            events.clone(),
            FakeReferenceSharing::default(),
        );

        let result = svc.delete_channel(sender(actor), channel_id).await;

        assert_eq!(
            result.is_ok(),
            allowed,
            "{channel_type:?} {team_id:?} {role_team} {role:?}"
        );
        if allowed {
            assert_eq!(repo.state.lock().unwrap().deleted_channels, [channel_id]);
            assert_eq!(events.events.lock().unwrap().len(), 1);
        } else {
            assert!(matches!(result, Err(ChannelMutationErr::Forbidden(_))));
            assert!(repo.state.lock().unwrap().deleted_channels.is_empty());
            assert!(events.events.lock().unwrap().is_empty());
        }
    }
}

#[tokio::test]
async fn channel_admin_is_not_a_team_admin() {
    let channel_id = Uuid::now_v7();
    let repo = FakeMutationRepo::new(channel_id, "macro|owner@example.com");
    {
        let mut state = repo.state.lock().unwrap();
        state.channel_type = ChannelType::Team;
        state.channel_team_id = Some(Uuid::now_v7());
        state.participants[1].role = ParticipantRole::Admin;
        state.participants[1].user_id = "macro|member@example.com".to_string();
    }
    let svc = mutation_service(
        repo.clone(),
        FakeEvents::default(),
        FakeReferenceSharing::default(),
    );

    let result = svc
        .delete_channel(sender("macro|member@example.com"), channel_id)
        .await;

    assert!(matches!(result, Err(ChannelMutationErr::Forbidden(_))));
    assert!(repo.state.lock().unwrap().deleted_channels.is_empty());
}

#[tokio::test]
async fn participating_workspace_admin_can_delete_teammates_private_or_public_channel() {
    for channel_type in [ChannelType::Private, ChannelType::Public] {
        let channel_id = Uuid::now_v7();
        let team_id = Uuid::now_v7();
        let owner = "macro|owner@example.com";
        let admin = "macro|member@example.com";
        let repo = FakeMutationRepo::new(channel_id, owner);
        {
            let mut state = repo.state.lock().unwrap();
            state.channel_type = channel_type;
            state.participants[1].user_id = admin.to_string();
            state
                .team_roles
                .insert((owner.to_string(), team_id), TeamRole::Member);
            state
                .team_roles
                .insert((admin.to_string(), team_id), TeamRole::Admin);
        }
        let svc = mutation_service(
            repo.clone(),
            FakeEvents::default(),
            FakeReferenceSharing::default(),
        );

        svc.delete_channel(sender(admin), channel_id).await.unwrap();

        assert_eq!(
            repo.state.lock().unwrap().deleted_channels,
            [channel_id],
            "{channel_type:?}"
        );
    }
}

#[tokio::test]
async fn non_participant_workspace_admin_cannot_delete_teammates_private_or_public_channel() {
    for channel_type in [ChannelType::Private, ChannelType::Public] {
        let channel_id = Uuid::now_v7();
        let team_id = Uuid::now_v7();
        let owner = "macro|owner@example.com";
        let admin = "macro|admin@example.com";
        let repo = FakeMutationRepo::new(channel_id, owner);
        {
            let mut state = repo.state.lock().unwrap();
            state.channel_type = channel_type;
            state
                .team_roles
                .insert((owner.to_string(), team_id), TeamRole::Member);
            state
                .team_roles
                .insert((admin.to_string(), team_id), TeamRole::Admin);
        }
        let svc = mutation_service(
            repo.clone(),
            FakeEvents::default(),
            FakeReferenceSharing::default(),
        );

        let result = svc.delete_channel(sender(admin), channel_id).await;

        assert!(
            matches!(result, Err(ChannelMutationErr::Forbidden(_))),
            "{channel_type:?}: {result:?}"
        );
        assert!(repo.state.lock().unwrap().deleted_channels.is_empty());
    }
}

#[tokio::test]
async fn workspace_admin_cannot_delete_private_or_public_channel_from_outside_team() {
    for channel_type in [ChannelType::Private, ChannelType::Public] {
        let channel_id = Uuid::now_v7();
        let admin_team = Uuid::now_v7();
        let other_team = Uuid::now_v7();
        let owner = "macro|owner@example.com";
        let admin = "macro|admin@example.com";
        let repo = FakeMutationRepo::new(channel_id, owner);
        {
            let mut state = repo.state.lock().unwrap();
            state.channel_type = channel_type;
            state.participants[1].user_id = admin.to_string();
            state
                .team_roles
                .insert((owner.to_string(), other_team), TeamRole::Member);
            state
                .team_roles
                .insert((admin.to_string(), admin_team), TeamRole::Admin);
        }
        let svc = mutation_service(
            repo.clone(),
            FakeEvents::default(),
            FakeReferenceSharing::default(),
        );

        let result = svc.delete_channel(sender(admin), channel_id).await;

        assert!(
            matches!(result, Err(ChannelMutationErr::Forbidden(_))),
            "{channel_type:?}: {result:?}"
        );
        assert!(repo.state.lock().unwrap().deleted_channels.is_empty());
    }
}

#[tokio::test]
async fn workspace_admin_cannot_delete_channel_without_active_owner_participant() {
    let channel_id = Uuid::now_v7();
    let team_id = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let admin = "macro|admin@example.com";
    let repo = FakeMutationRepo::new(channel_id, owner);
    {
        let mut state = repo.state.lock().unwrap();
        state.channel_type = ChannelType::Private;
        state
            .participants
            .retain(|p| p.role != ParticipantRole::Owner);
        state.participants[0].user_id = admin.to_string();
        state
            .team_roles
            .insert((owner.to_string(), team_id), TeamRole::Member);
        state
            .team_roles
            .insert((admin.to_string(), team_id), TeamRole::Admin);
    }
    let svc = mutation_service(
        repo.clone(),
        FakeEvents::default(),
        FakeReferenceSharing::default(),
    );

    let result = svc.delete_channel(sender(admin), channel_id).await;

    assert!(matches!(result, Err(ChannelMutationErr::Forbidden(_))));
    assert!(repo.state.lock().unwrap().deleted_channels.is_empty());
}

#[tokio::test]
async fn workspace_admin_cannot_delete_direct_agent_conversation() {
    let channel_id = Uuid::now_v7();
    let team_id = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let admin = "macro|admin@example.com";
    let repo = FakeMutationRepo::new(channel_id, owner);
    {
        let mut state = repo.state.lock().unwrap();
        state.channel_type = ChannelType::Private;
        state.direct_agent = true;
        state.participants[1].user_id = admin.to_string();
        state
            .team_roles
            .insert((owner.to_string(), team_id), TeamRole::Member);
        state
            .team_roles
            .insert((admin.to_string(), team_id), TeamRole::Admin);
    }
    let svc = mutation_service(
        repo.clone(),
        FakeEvents::default(),
        FakeReferenceSharing::default(),
    );

    let result = svc.delete_channel(sender(admin), channel_id).await;

    assert!(matches!(result, Err(ChannelMutationErr::Forbidden(_))));
    assert!(repo.state.lock().unwrap().deleted_channels.is_empty());
}

#[cfg(feature = "entity_mutation")]
#[tokio::test]
async fn permanent_delete_checks_team_authority_after_view_access() {
    use entity_access_core::models::{Entity, EntityPermission, ViewOnly};
    use entity_mutation_core::DeleteEntityPermanently;

    for allowed in [true, false] {
        let channel_id = Uuid::now_v7();
        let team_id = Uuid::now_v7();
        let actor = "macro|member@example.com";
        let repo = FakeMutationRepo::new(channel_id, "macro|owner@example.com");
        {
            let mut state = repo.state.lock().unwrap();
            state.channel_type = ChannelType::Team;
            state.channel_team_id = Some(team_id);
            if allowed {
                state
                    .team_roles
                    .insert((actor.to_string(), team_id), TeamRole::Admin);
            }
        }
        let svc = mutation_service(
            repo.clone(),
            FakeEvents::default(),
            FakeReferenceSharing::default(),
        );
        let entity = Entity {
            entity_id: channel_id.to_string(),
            entity_type: EntityType::Channel,
        };
        let receipt = EntityAccessReceipt::<ViewOnly>::try_new_authenticated_user(
            macro_id(actor),
            entity.clone(),
            EntityPermission::ChannelViewOnly,
        )
        .unwrap();

        let entity = EntityType::Channel.with_entity_string(channel_id.to_string());
        let result = svc.delete_entity_permanently(entity, receipt).await;

        assert_eq!(result.is_ok(), allowed);
        assert_eq!(
            repo.state.lock().unwrap().deleted_channels.len(),
            usize::from(allowed)
        );
    }
}
