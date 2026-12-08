use ::activity_core::Action;
use ::activity_core::Actor;
use ::activity_core::EntityType;
use bot_id::BotId;
use chrono::Utc;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use macro_event_broker_core::Event;

use super::*;
use crate::broker_events::{
    ChannelAccessRequestedMetadata, ChannelCreatedMetadata, ChannelParticipantAddedMetadata,
};
use crate::models::ChannelType;
use messages_core::events::MessagePostedMetadata;

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(id.to_string()).expect("valid user id")
}

fn envelope(event: ChannelTopicEvent) -> Event<ChannelTopicEvent> {
    Event::with_event_id(Uuid::now_v7(), event)
}

const CHANNEL_ID: Uuid = Uuid::from_u128(7);

fn posted(parent: MessageParent, created_at: chrono::DateTime<Utc>) -> MessagePostedMetadata {
    MessagePostedMetadata {
        silent: false,
        parent,
        message_id: Uuid::from_u128(8),
        thread_id: None,
        root_id: Uuid::from_u128(8),
        sender: Actor::new_from_bot(BotId::new_from_uuid(Uuid::from_u128(9))),
        triggered_by: Some("macro|teo@example.com".to_string()),
        content: "hi".to_string(),
        mentions: vec![],
        attachments: vec![],
        created_at,
    }
}

#[test]
fn rename_preserves_names_and_skips_noops() {
    let metadata = crate::broker_events::ChannelUpdatedMetadata {
        channel_id: CHANNEL_ID,
        actor: user("macro|actor@example.com"),
        previous_name: Some("Before".into()),
        channel_name: Some("After".into()),
    };
    let event = envelope(ChannelTopicEvent::Updated(metadata.clone()));
    let Ingest::Insert(rows) = event.event.ingest(event.event_id) else {
        panic!("expected rename");
    };
    assert_eq!(
        rows[0].action,
        Action::Renamed(::activity_core::models::NameChange {
            from: Some("Before".into()),
            to: Some("After".into()),
        })
    );
    let unchanged = envelope(ChannelTopicEvent::Updated(
        crate::broker_events::ChannelUpdatedMetadata {
            channel_name: metadata.previous_name.clone(),
            ..metadata
        },
    ));
    assert_eq!(unchanged.event.ingest(unchanged.event_id), Ingest::Ignore);
}

#[test]
fn picture_changes_are_attributed_and_replay_stable() {
    let event = envelope(ChannelTopicEvent::PictureChanged(
        crate::broker_events::ChannelPictureChangedMetadata {
            channel_id: CHANNEL_ID,
            actor: user("macro|actor@example.com"),
        },
    ));
    let first = event.event.ingest(event.event_id);
    assert_eq!(first, event.event.ingest(event.event_id));
    let Ingest::Insert(rows) = first else {
        panic!("expected picture activity");
    };
    assert_eq!(rows[0].action, Action::PictureChanged);
    assert_eq!(rows[0].actor.as_ref(), "macro|actor@example.com");
    assert_eq!(rows[0].entity_id, CHANNEL_ID.to_string());
}

#[test]
fn message_posted_maps_to_messaged_with_triggered_by_as_subject() {
    let created_at = Utc::now();
    let event_id = Uuid::now_v7();
    let event = MessageTopicEvent::Posted(posted(MessageParent::Channel(CHANNEL_ID), created_at));

    let Ingest::Insert(activities) = ingest_message_event(event_id, &event) else {
        panic!("expected activities");
    };
    assert_eq!(activities.len(), 1);
    assert_eq!(activities[0].action, Action::Messaged);
    // Delegation: the triggering user is the subject; the sender the actor.
    assert_eq!(activities[0].subject_id, "macro|teo@example.com");
    assert_eq!(
        activities[0].actor.as_ref(),
        Actor::new_from_bot(BotId::new_from_uuid(Uuid::from_u128(9))).as_ref()
    );
    assert_eq!(activities[0].occurred_at, created_at);
    assert_eq!(activities[0].entity_id, CHANNEL_ID.to_string());
    assert_eq!(activities[0].entity_type, EntityType::Channel);
}

#[test]
fn a_message_from_an_account_manager_stays_the_senders_activity() {
    let mut posted = posted(MessageParent::Channel(CHANNEL_ID), Utc::now());
    posted.sender = Actor::new_from_user(user("macro|managed@example.com"));
    posted.triggered_by = Some("macro|manager@example.com".to_string());

    let Ingest::Insert(activities) =
        ingest_message_event(Uuid::now_v7(), &MessageTopicEvent::Posted(posted))
    else {
        panic!("expected activities");
    };

    assert_eq!(activities[0].subject_id, "macro|managed@example.com");
}

#[test]
fn document_discussion_posts_record_no_activity() {
    let event = MessageTopicEvent::Posted(posted(
        MessageParent::parse("document", "doc-1").unwrap(),
        Utc::now(),
    ));
    assert!(matches!(
        ingest_message_event(Uuid::now_v7(), &event),
        Ingest::Ignore
    ));
}

#[test]
fn participant_added_yields_one_activity_per_user_with_stable_ordinals() {
    let event = envelope(ChannelTopicEvent::ParticipantAdded(
        ChannelParticipantAddedMetadata {
            channel_id: CHANNEL_ID,
            channel_type: ChannelType::Public,
            added_by: Actor::new_from_user(user("macro|admin@example.com")),
            added_user_ids: vec![user("macro|a@example.com"), user("macro|b@example.com")],
        },
    ));

    let Ingest::Insert(activities) = event.event.ingest(event.event_id) else {
        panic!("expected activities");
    };
    assert_eq!(activities.len(), 2);
    assert_ne!(activities[0].id, activities[1].id);
    assert!(
        activities
            .iter()
            .all(|a| a.subject_id == "macro|admin@example.com")
    );
    assert_eq!(
        activities[0].action,
        Action::ParticipantAdded(::activity_core::ParticipantChange {
            participant: Actor::new_from_user(user("macro|a@example.com"))
        })
    );

    // Replay derives identical ids.
    let Ingest::Insert(replayed) = event.event.ingest(event.event_id) else {
        panic!("expected activities");
    };
    assert_eq!(activities[0].id, replayed[0].id);
    assert_eq!(activities[1].id, replayed[1].id);
}

#[test]
fn access_requested_keeps_the_requesters_name_from_the_event() {
    let metadata = ChannelAccessRequestedMetadata {
        channel_id: CHANNEL_ID,
        request_id: Uuid::from_u128(3),
        requester_id: user("macro|sarah@example.com"),
        requester_name: Some("Sarah Lee".to_string()),
    };
    let event = envelope(ChannelTopicEvent::AccessRequested(metadata.clone()));

    let Ingest::Insert(activities) = event.event.ingest(event.event_id) else {
        panic!("expected activities");
    };
    assert_eq!(activities.len(), 1);
    assert_eq!(activities[0].subject_id, "macro|sarah@example.com");
    assert_eq!(
        activities[0].action,
        Action::AccessRequested(::activity_core::AccessRequest {
            request_id: Uuid::from_u128(3),
            requester_name: Some("Sarah Lee".to_string()),
        })
    );

    // Events from before the name was added still decode, without one.
    let mut old = serde_json::to_value(ChannelTopicEvent::AccessRequested(metadata))
        .expect("event serializes");
    old["metadata"]
        .as_object_mut()
        .expect("metadata object")
        .remove("requester_name");
    let ChannelTopicEvent::AccessRequested(decoded) =
        serde_json::from_value(old).expect("old event decodes")
    else {
        panic!("expected an access request");
    };
    assert_eq!(decoded.requester_name, None);
}

#[test]
fn created_maps_to_created_by_the_actor() {
    let event = envelope(ChannelTopicEvent::Created(ChannelCreatedMetadata {
        channel_id: CHANNEL_ID,
        actor: Actor::new_from_user(user("macro|owner@example.com")),
        on_behalf_of: None,
        channel_type: ChannelType::Public,
        channel_name: Some("general".to_string()),
        participant_user_ids: vec![user("macro|owner@example.com")],
    }));

    let Ingest::Insert(activities) = event.event.ingest(event.event_id) else {
        panic!("expected activities");
    };
    assert_eq!(activities[0].action, Action::Created);
    assert_eq!(activities[0].actor.as_ref(), "macro|owner@example.com");
    assert_eq!(activities[0].subject_id, "macro|owner@example.com");
}

#[test]
fn created_by_system_stays_on_the_owner_feed() {
    let event = envelope(ChannelTopicEvent::Created(ChannelCreatedMetadata {
        channel_id: CHANNEL_ID,
        actor: Actor::new_from_bot(bot_id::MACRO_SYSTEM_BOT_ID),
        on_behalf_of: Some(user("macro|owner@example.com")),
        channel_type: ChannelType::Private,
        channel_name: Some("Macro Support x owner".to_string()),
        participant_user_ids: vec![user("macro|owner@example.com")],
    }));

    let Ingest::Insert(activities) = event.event.ingest(event.event_id) else {
        panic!("expected activities");
    };
    assert_eq!(activities[0].action, Action::Created);
    assert_eq!(
        activities[0].actor.as_ref(),
        Actor::new_from_bot(bot_id::MACRO_SYSTEM_BOT_ID).as_ref()
    );
    assert_eq!(activities[0].subject_id, "macro|owner@example.com");
}

#[test]
fn an_agents_credential_request_is_a_request_row_in_its_channel_by_the_agent() {
    let agent = user("macro|agent@example.com");
    let owner = user("macro|owner@example.com");
    let expires_at: chrono::DateTime<Utc> = "2026-12-04T12:00:00Z".parse().expect("valid time");
    let requested =
        PasswordTopicEvent::CredentialRequested(password_events::CredentialRequestedMetadata {
            agent_user_id: agent.clone(),
            team_id: Uuid::from_u128(1),
            request_id: Uuid::from_u128(3),
            channel_id: CHANNEL_ID,
            need: CredentialNeed::Card,
            host: None,
            purpose: "Renew the domain".into(),
            expires_at,
            addressed_to: vec![owner.clone()],
        });
    let event_id = Uuid::now_v7();
    let Ingest::Insert(rows) = ingest_password_event(event_id, &requested) else {
        panic!("expected a request row");
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].entity_type, EntityType::Channel);
    assert_eq!(rows[0].entity_id, CHANNEL_ID.to_string());
    assert_eq!(rows[0].actor.as_ref(), "macro|agent@example.com");
    assert_eq!(
        rows[0].action,
        Action::AgentRequested(AgentRequest {
            request_id: Uuid::from_u128(3),
            agent_user_id: user("macro|agent@example.com"),
            kind: AgentRequestKind::Credential {
                need: AgentCredentialNeed::Card,
                host: None,
            },
            purpose: "Renew the domain".into(),
            expires_at,
            addressed_to: vec![owner],
        })
    );

    // A vault fact addressed to the agent alone is not channel activity.
    let answered = PasswordTopicEvent::CredentialRequestAnswered(
        password_events::CredentialRequestAnsweredMetadata {
            recipient_user_id: agent,
            team_id: Uuid::from_u128(1),
            request_id: Uuid::from_u128(3),
            status: password_events::CredentialRequestOutcome::Answered,
            item_id: Some(Uuid::from_u128(2)),
        },
    );
    assert!(matches!(
        ingest_password_event(Uuid::now_v7(), &answered),
        Ingest::Ignore
    ));
}

#[test]
fn an_agents_approval_request_is_a_request_row_in_its_channel_by_the_agent() {
    let agent = user("macro|agent@example.com");
    let owner = user("macro|owner@example.com");
    let expires_at: chrono::DateTime<Utc> = "2026-12-04T12:00:00Z".parse().expect("valid time");
    let requested = agent_approval_events::AgentApprovalTopicEvent::Requested(
        agent_approval_events::AgentApprovalRequestedMetadata {
            agent_user_id: agent.clone(),
            team_id: Uuid::from_u128(1),
            request_id: Uuid::from_u128(3),
            channel_id: CHANNEL_ID,
            danger: agent_approval_events::AgentApprovalDanger::DeleteData,
            purpose: "Delete the old staging bucket?".into(),
            screenshot: Some(agent_approval_events::AgentApprovalScreenshot {
                file_id: "file-1".into(),
                width: 640,
                height: 480,
            }),
            expires_at,
            addressed_to: vec![owner.clone()],
        },
    );
    let Ingest::Insert(rows) = ingest_agent_approval_event(Uuid::now_v7(), &requested) else {
        panic!("expected a request row");
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].entity_type, EntityType::Channel);
    assert_eq!(rows[0].entity_id, CHANNEL_ID.to_string());
    assert_eq!(rows[0].actor.as_ref(), "macro|agent@example.com");
    assert_eq!(
        rows[0].action,
        Action::AgentRequested(AgentRequest {
            request_id: Uuid::from_u128(3),
            agent_user_id: user("macro|agent@example.com"),
            kind: AgentRequestKind::Approval {
                danger: AgentApprovalDanger::DeleteData,
                screenshot: Some(AgentRequestScreenshot {
                    file_id: "file-1".into(),
                    width: 640,
                    height: 480,
                }),
            },
            purpose: "Delete the old staging bucket?".into(),
            expires_at,
            addressed_to: vec![owner],
        })
    );

    // The answer is addressed to the agent alone and is not channel activity.
    let answered = agent_approval_events::AgentApprovalTopicEvent::Answered(
        agent_approval_events::AgentApprovalAnsweredMetadata {
            recipient_user_id: agent,
            team_id: Uuid::from_u128(1),
            request_id: Uuid::from_u128(3),
            status: agent_approval_events::AgentApprovalOutcome::Approved,
        },
    );
    assert!(matches!(
        ingest_agent_approval_event(Uuid::now_v7(), &answered),
        Ingest::Ignore
    ));
}
