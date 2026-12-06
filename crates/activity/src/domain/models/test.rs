use macro_user_id::user_id::MacroUserIdStr;
use serde_json::json;

use super::*;

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(id.to_string()).expect("valid user id")
}

#[test]
fn every_action_maps_to_stable_columns() {
    let participant = Actor::new_from_user(user("macro|sarah@example.com"));
    // Every variant, pinned: these strings and payload shapes are the
    // durable storage contract and must never change for existing tags.
    let cases: Vec<(Action, &str, Option<serde_json::Value>)> = vec![
        (Action::Created, "created", None),
        (Action::Edited, "edited", None),
        (Action::Opened, "opened", None),
        (Action::Deleted, "deleted", None),
        (Action::Messaged, "messaged", None),
        (Action::Sent, "sent", None),
        (Action::PictureChanged, "picture_changed", None),
        (
            Action::Renamed(NameChange {
                from: Some("Old".into()),
                to: Some("New".into()),
            }),
            "renamed",
            Some(json!({"from":"Old", "to":"New"})),
        ),
        (
            Action::CallEnded(CallEnd {
                call_id: "call-1".into(),
                duration_ms: 480_000,
            }),
            "call_ended",
            Some(json!({"call_id":"call-1", "duration_ms":480_000})),
        ),
        (Action::Responded, "responded", None),
        (
            Action::TaskAdded(InitiativeTaskChange {
                task_id: "task-1".into(),
            }),
            "task_added",
            Some(json!({"task_id":"task-1"})),
        ),
        (
            Action::TaskRemoved(InitiativeTaskChange {
                task_id: "task-1".into(),
            }),
            "task_removed",
            Some(json!({"task_id":"task-1"})),
        ),
        (
            Action::PropertyChanged(PropertyChange {
                property: "prop-1".to_string(),
                from: None,
                to: Some(json!("Done")),
            }),
            "property_changed",
            Some(json!({ "property": "prop-1", "from": null, "to": "Done" })),
        ),
        (
            Action::ParticipantAdded(ParticipantChange {
                participant: participant.clone(),
            }),
            "participant_added",
            Some(json!({ "participant": "macro|sarah@example.com" })),
        ),
        (
            Action::ParticipantRemoved(ParticipantChange { participant }),
            "participant_removed",
            Some(json!({ "participant": "macro|sarah@example.com" })),
        ),
        (
            Action::CallStarted(CallStart {
                call_id: "call-1".to_string(),
            }),
            "call_started",
            Some(json!({ "call_id": "call-1" })),
        ),
        (
            Action::AccessRequested(AccessRequest {
                request_id: Uuid::from_u128(1),
                requester_name: None,
            }),
            "access_requested",
            Some(json!({ "request_id": "00000000-0000-0000-0000-000000000001" })),
        ),
        (
            Action::AccessRequested(AccessRequest {
                request_id: Uuid::from_u128(1),
                requester_name: Some("Sarah Lee".to_string()),
            }),
            "access_requested",
            Some(json!({
                "request_id": "00000000-0000-0000-0000-000000000001",
                "requester_name": "Sarah Lee",
            })),
        ),
        (
            Action::TimeLogged(TimeLog {
                minutes: 90,
                entry_date: NaiveDate::from_ymd_opt(2026, 11, 20).expect("valid date"),
                source: TimeLogSource::Timer,
            }),
            "time_logged",
            Some(json!({ "minutes": 90, "entry_date": "2026-11-20", "source": "timer" })),
        ),
        (
            Action::RecordMerged(RecordMerge {
                merge_id: Uuid::from_u128(7),
                merged: vec![MergedRecordName {
                    id: "00000000-0000-0000-0000-000000000008".into(),
                    name: Some("Wrenmoor Univ.".into()),
                }],
                dropped: vec![DroppedPropertyValue {
                    property: "00000001-0000-0000-0000-000000000012".into(),
                    record: "00000000-0000-0000-0000-000000000008".into(),
                    value: json!({"type": "Number", "value": 5}),
                }],
            }),
            "record_merged",
            Some(json!({
                "merge_id": "00000000-0000-0000-0000-000000000007",
                "merged": [{"id": "00000000-0000-0000-0000-000000000008", "name": "Wrenmoor Univ."}],
                "dropped": [{
                    "property": "00000001-0000-0000-0000-000000000012",
                    "record": "00000000-0000-0000-0000-000000000008",
                    "value": {"type": "Number", "value": 5},
                }],
            })),
        ),
        (
            Action::AgentRequested(AgentRequest {
                request_id: Uuid::from_u128(1),
                agent_user_id: user("macro|agent@example.com"),
                kind: AgentRequestKind::Credential {
                    need: AgentCredentialNeed::Login,
                    host: Some("billing.example.com".into()),
                },
                purpose: "Download this month's invoice".into(),
                expires_at: "2026-12-04T12:00:00Z".parse().expect("valid time"),
                addressed_to: vec![user("macro|sarah@example.com")],
            }),
            "agent_requested",
            Some(json!({
                "request_id": "00000000-0000-0000-0000-000000000001",
                "agent_user_id": "macro|agent@example.com",
                "kind": "credential",
                "need": "login",
                "host": "billing.example.com",
                "purpose": "Download this month's invoice",
                "expires_at": "2026-12-04T12:00:00Z",
                "addressed_to": ["macro|sarah@example.com"],
            })),
        ),
        (
            Action::AgentRequested(AgentRequest {
                request_id: Uuid::from_u128(2),
                agent_user_id: user("macro|agent@example.com"),
                kind: AgentRequestKind::Approval {
                    danger: AgentApprovalDanger::SendMoney,
                    screenshot: Some(AgentRequestScreenshot {
                        file_id: "file-1".into(),
                        width: 1280,
                        height: 800,
                    }),
                },
                purpose: "Pay this month's invoice?".into(),
                expires_at: "2026-12-04T12:00:00Z".parse().expect("valid time"),
                addressed_to: vec![user("macro|sarah@example.com")],
            }),
            "agent_requested",
            Some(json!({
                "request_id": "00000000-0000-0000-0000-000000000002",
                "agent_user_id": "macro|agent@example.com",
                "kind": "approval",
                "danger": "send_money",
                "screenshot": {"file_id": "file-1", "width": 1280, "height": 800},
                "purpose": "Pay this month's invoice?",
                "expires_at": "2026-12-04T12:00:00Z",
                "addressed_to": ["macro|sarah@example.com"],
            })),
        ),
        (
            Action::AgentRequested(AgentRequest {
                request_id: Uuid::from_u128(3),
                agent_user_id: user("macro|agent@example.com"),
                kind: AgentRequestKind::Approval {
                    danger: AgentApprovalDanger::AcceptTerms,
                    screenshot: None,
                },
                purpose: "Accept the renewal terms?".into(),
                expires_at: "2026-12-04T12:00:00Z".parse().expect("valid time"),
                addressed_to: vec![user("macro|sarah@example.com")],
            }),
            "agent_requested",
            Some(json!({
                "request_id": "00000000-0000-0000-0000-000000000003",
                "agent_user_id": "macro|agent@example.com",
                "kind": "approval",
                "danger": "accept_terms",
                "screenshot": null,
                "purpose": "Accept the renewal terms?",
                "expires_at": "2026-12-04T12:00:00Z",
                "addressed_to": ["macro|sarah@example.com"],
            })),
        ),
    ];

    for (action, expected_tag, expected_payload) in cases {
        let (tag, payload) = action.to_columns();
        assert_eq!(tag, expected_tag, "tag for {action:?}");
        // Reads select by `ActionTag`; it must name the same stored string.
        let selected: &str = ActionTag::from(&action).into();
        assert_eq!(selected, expected_tag, "ActionTag for {action:?}");
        assert_eq!(payload, expected_payload, "payload for {action:?}");
        // VIEW_ACTION_TAGS is the SQL-side mirror of is_view: every variant
        // must agree so tag-filtering queries classify rows identically.
        assert_eq!(
            VIEW_ACTION_TAGS.contains(&tag),
            action.is_view(),
            "VIEW_ACTION_TAGS disagrees with is_view for {action:?}"
        );

        // The read codec is the exact inverse: every stored pair decodes
        // back to the action that produced it.
        let decoded = Action::from_columns(tag, payload.as_ref())
            .unwrap_or_else(|e| panic!("decode {tag}: {e}"));
        assert_eq!(decoded, action, "round-trip for {tag}");
    }
}

#[test]
fn unknown_tags_decode_to_recorded_unknown_preserving_the_row() {
    let payload = Some(json!({ "novel": true }));

    let (recorded, error) =
        RecordedAction::from_columns("future_action".to_string(), payload.clone());

    assert_eq!(
        recorded,
        RecordedAction::Unknown {
            tag: "future_action".to_string(),
            payload,
        }
    );
    assert!(matches!(error, Some(ActionDecodeError::UnknownTag)));
}

#[test]
fn undecodable_payload_on_a_known_tag_degrades_to_unknown() {
    let garbage = Some(json!({ "property": 42 }));

    let (recorded, error) =
        RecordedAction::from_columns("property_changed".to_string(), garbage.clone());

    assert_eq!(
        recorded,
        RecordedAction::Unknown {
            tag: "property_changed".to_string(),
            payload: garbage,
        }
    );
    assert!(matches!(error, Some(ActionDecodeError::InvalidPayload(_))));
}

#[test]
fn missing_payload_on_a_payload_tag_is_an_explicit_error() {
    assert!(matches!(
        Action::from_columns("call_started", None),
        Err(ActionDecodeError::MissingPayload)
    ));
}

#[test]
fn extra_payload_on_a_payload_free_tag_is_ignored() {
    // A newer writer may start attaching payloads to today's payload-free
    // tags; old readers must keep decoding the tag they know.
    let decoded = Action::from_columns("edited", Some(&json!({ "future": 1 }))).unwrap();
    assert_eq!(decoded, Action::Edited);
}

#[test]
fn only_opened_is_a_view() {
    assert!(Action::Opened.is_view());
    assert!(!Action::Created.is_view());
    assert!(!Action::Edited.is_view());
    assert!(!Action::Deleted.is_view());
}

#[test]
fn activity_ids_are_deterministic_per_event_and_ordinal() {
    let event_id = Uuid::from_u128(7);

    assert_eq!(activity_id(event_id, 0), activity_id(event_id, 0));
    assert_ne!(activity_id(event_id, 0), activity_id(event_id, 1));
    assert_ne!(activity_id(event_id, 0), activity_id(Uuid::from_u128(8), 0));
}

#[test]
fn attribution_direct_leaves_subject_on_the_actor() {
    let actor = Actor::new_from_user(user("macro|teo@example.com"));
    let attribution = Attribution::direct(actor.clone());

    assert_eq!(attribution.actor(), actor);
    assert_eq!(attribution.on_behalf_of(), None);

    let activity = Activity::attributed(
        Uuid::from_u128(4),
        0,
        attribution,
        EntityType::Document,
        "doc-1",
        CommonAction::Created,
        Utc::now(),
    );
    assert_eq!(activity.actor, actor);
    assert_eq!(activity.subject_id, "macro|teo@example.com");
}

#[test]
fn attribution_delegated_keeps_actor_and_scopes_the_subject() {
    let actor = Actor::new_from_user(user("macro|agent@example.com"));
    let subject = user("macro|teo@example.com");
    let attribution = Attribution::delegated(actor.clone(), subject.clone());

    assert_eq!(attribution.actor(), actor);
    assert_eq!(attribution.on_behalf_of(), Some(subject));

    let activity = Activity::attributed(
        Uuid::from_u128(5),
        0,
        attribution,
        EntityType::Document,
        "doc-1",
        CommonAction::Edited,
        Utc::now(),
    );
    assert_eq!(activity.actor, actor);
    assert_eq!(activity.subject_id, "macro|teo@example.com");
}

#[test]
fn creation_principal_attributes_the_mechanical_actor() {
    let teo = user("macro|teo@example.com");
    let bot = bot_id::BotId::new_from_uuid(Uuid::from_u128(0xB07A));
    let team_bot = bot_id::NonSystemBotId::new(bot).unwrap();

    let by_user = Attribution::from(&CreationPrincipal::User(teo.clone()));
    let for_user = Attribution::from(&CreationPrincipal::BotForUser {
        bot,
        user: teo.clone(),
    });
    let by_team_bot = Attribution::from(&CreationPrincipal::TeamBot {
        bot: team_bot,
        team: Uuid::from_u128(9),
    });

    assert_eq!(by_user.actor().as_ref(), "macro|teo@example.com");
    assert_eq!(by_user.on_behalf_of(), None);
    assert_eq!(
        for_user.actor().as_ref(),
        "bot|00000000-0000-0000-0000-00000000b07a"
    );
    assert_eq!(for_user.on_behalf_of(), Some(teo));
    assert_eq!(
        by_team_bot.actor().as_ref(),
        "bot|00000000-0000-0000-0000-00000000b07a"
    );
    assert_eq!(by_team_bot.on_behalf_of(), None);
}

#[test]
fn subject_is_the_actor_unless_delegated() {
    let direct = Activity::common(
        Uuid::from_u128(1),
        0,
        Actor::new_from_user(user("macro|teo@example.com")),
        None,
        EntityType::Document,
        "doc-1",
        CommonAction::Edited,
        Utc::now(),
    );
    assert_eq!(direct.subject_id, "macro|teo@example.com");
    assert_eq!(direct.actor.as_ref(), "macro|teo@example.com");

    let delegated = Activity::common(
        Uuid::from_u128(2),
        0,
        Actor::new_from_user(user("macro|other@example.com")),
        Some(user("macro|teo@example.com")),
        EntityType::Document,
        "doc-1",
        CommonAction::Edited,
        Utc::now(),
    );
    assert_eq!(delegated.subject_id, "macro|teo@example.com");
    assert_eq!(delegated.actor.as_ref(), "macro|other@example.com");
}

#[test]
fn from_domain_projects_the_owning_kind_and_action() {
    struct FixtureActivity {
        id: String,
    }
    impl DomainActivity for FixtureActivity {
        const ENTITY_TYPE: EntityType = EntityType::Channel;
        fn entity_id(&self) -> &str {
            &self.id
        }
        fn into_action(self) -> Action {
            Action::Messaged
        }
    }

    let activity = Activity::from_domain(
        Uuid::from_u128(3),
        0,
        Actor::new_from_user(user("macro|teo@example.com")),
        None,
        FixtureActivity {
            id: "chan-1".to_string(),
        },
        Utc::now(),
    );
    assert_eq!(activity.entity_type, EntityType::Channel);
    assert_eq!(activity.entity_id, "chan-1");
    assert_eq!(activity.action, Action::Messaged);
}
