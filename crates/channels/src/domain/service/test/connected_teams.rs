use super::*;
use std::collections::BTreeSet;

fn owner_on_team(channel_id: Uuid, team_id: Uuid) -> FakeMutationRepo {
    let repo = FakeMutationRepo::new(channel_id, "macro|owner@example.com");
    {
        let mut state = repo.state.lock().unwrap();
        state.user_team_id = Some(team_id);
        state.team_members = vec![
            "macro|owner@example.com".to_string(),
            "macro|teammate@example.com".to_string(),
            "macro|support@macro.com".to_string(),
        ];
    }
    repo
}

#[tokio::test]
async fn creating_a_connected_teams_channel_announces_it_as_the_system_for_the_owner() {
    let channel_id = Uuid::now_v7();
    let (team_a, team_b) = (Uuid::now_v7(), Uuid::now_v7());
    let repo = owner_on_team(channel_id, team_a);
    let events = FakeEvents::default();
    let svc = mutation_service(
        repo.clone(),
        events.clone(),
        FakeReferenceSharing::default(),
    );

    let response = svc
        .create_connected_teams_channel(
            macro_id("macro|owner@example.com"),
            CreateConnectedTeamsChannelRequest {
                name: "  Acme x Macro ".to_string(),
                team_ids: BTreeSet::from([team_a, team_b]),
            },
        )
        .await
        .unwrap();

    assert_eq!(response.id, channel_id.to_string());
    assert_eq!(
        repo.state.lock().unwrap().connected_channel_requests,
        vec![(
            "macro|owner@example.com".to_string(),
            CreateConnectedTeamsChannelRequest {
                name: "Acme x Macro".to_string(),
                team_ids: BTreeSet::from([team_a, team_b]),
            },
        )]
    );
    let events = events.events.lock().unwrap();
    let [
        ChannelEvent::ChannelCreated {
            channel_id: created_id,
            actor,
            on_behalf_of,
            channel_type,
            channel_name,
            participant_user_ids,
        },
    ] = events.as_slice()
    else {
        panic!("expected one channel created event, got {events:?}");
    };
    assert_eq!(*created_id, channel_id);
    assert_eq!(
        actor.as_bot().map(|bot| bot.bot_id()),
        Some(bot_id::MACRO_SYSTEM_BOT_ID)
    );
    assert_eq!(
        on_behalf_of.as_ref().map(|owner| owner.as_ref()),
        Some("macro|owner@example.com")
    );
    assert_eq!(*channel_type, ChannelType::Private);
    assert_eq!(channel_name.as_deref(), Some("Acme x Macro"));
    assert_eq!(
        participant_user_ids
            .iter()
            .map(|id| id.as_ref())
            .collect::<Vec<_>>(),
        vec![
            "macro|owner@example.com",
            "macro|support@macro.com",
            "macro|teammate@example.com",
        ]
    );
}

#[tokio::test]
async fn a_connected_teams_channel_needs_two_teams() {
    let channel_id = Uuid::now_v7();
    let team_a = Uuid::now_v7();
    let repo = owner_on_team(channel_id, team_a);
    let events = FakeEvents::default();
    let svc = mutation_service(
        repo.clone(),
        events.clone(),
        FakeReferenceSharing::default(),
    );

    let result = svc
        .create_connected_teams_channel(
            macro_id("macro|owner@example.com"),
            CreateConnectedTeamsChannelRequest {
                name: "Acme x Macro".to_string(),
                team_ids: BTreeSet::from([team_a]),
            },
        )
        .await;

    assert!(matches!(result, Err(ChannelMutationErr::BadRequest(_))));
    assert!(
        repo.state
            .lock()
            .unwrap()
            .connected_channel_requests
            .is_empty()
    );
    assert!(events.events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_connected_teams_channel_refuses_an_owner_on_none_of_its_teams() {
    let channel_id = Uuid::now_v7();
    let repo = owner_on_team(channel_id, Uuid::now_v7());
    let events = FakeEvents::default();
    let svc = mutation_service(
        repo.clone(),
        events.clone(),
        FakeReferenceSharing::default(),
    );

    let result = svc
        .create_connected_teams_channel(
            macro_id("macro|owner@example.com"),
            CreateConnectedTeamsChannelRequest {
                name: "Acme x Macro".to_string(),
                team_ids: BTreeSet::from([Uuid::now_v7(), Uuid::now_v7()]),
            },
        )
        .await;

    assert!(matches!(result, Err(ChannelMutationErr::Unauthorized(_))));
    assert!(
        repo.state
            .lock()
            .unwrap()
            .connected_channel_requests
            .is_empty()
    );
    assert!(events.events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn joining_a_connected_team_records_no_contact_interactions_for_the_connected_channel() {
    let team_channel_id = Uuid::now_v7();
    let connected_channel_id = Uuid::now_v7();
    let repo = FakeMutationRepo::new(team_channel_id, "macro|owner@example.com");
    repo.state.lock().unwrap().connected_channel_id = Some(connected_channel_id);
    let events = FakeEvents::default();
    let svc = mutation_service(repo, events.clone(), FakeReferenceSharing::default());

    svc.auto_join_by_team_id(&Uuid::now_v7(), &macro_id("macro|joiner@example.com"))
        .await
        .unwrap();

    let auto_joined_channels: Vec<Uuid> = events
        .events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|event| match event {
            ChannelEvent::MembersAutoJoined { channel_id, .. } => Some(*channel_id),
            _ => None,
        })
        .collect();
    assert_eq!(auto_joined_channels, vec![team_channel_id]);
}

#[tokio::test]
async fn a_connected_teams_channel_cannot_become_a_team_channel() {
    let channel_id = Uuid::now_v7();
    let repo = owner_on_team(channel_id, Uuid::now_v7());
    repo.state.lock().unwrap().connected_teams_channel = true;
    let svc = mutation_service(
        repo.clone(),
        FakeEvents::default(),
        FakeReferenceSharing::default(),
    );

    let err = svc
        .patch_channel(
            patch_receipt("macro|owner@example.com", channel_id, AccessRole::Owner),
            PatchChannelRequest {
                channel_name: None,
                convert_to_team_channel: Some(true),
                auto_join_team: None,
            },
        )
        .await
        .unwrap_err();

    assert!(matches!(err, ChannelMutationErr::BadRequest(_)));
    assert!(repo.state.lock().unwrap().channel_patches.is_empty());
}
