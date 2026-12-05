use macro_event_broker_core::{Event, MacroEvent};
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::{Value, json};
use uuid::Uuid;

use super::*;

const TEAM_ID: &str = "3f6f8b0a-6f9f-4a3f-9c3a-2b1e5d4c7a90";
const INVITE_ID: &str = "0197f776-6e7b-7c69-a251-780ae754d3e4";
const EVENT_ID: &str = "01998a30-1a2b-7c3d-9e4f-5a6b7c8d9e0f";
const BOT_ID: &str = "6d5e2c1b-3a4f-4b8e-9c7d-1e2f3a4b5c6d";
const SESSION_ID: &str = "0199a7c4-52e1-7d3b-8f60-2c9d4e5f6a7b";
const PROJECT_ID: &str = "0199a7c4-52e1-7d3b-8f60-2c9d4e5f6a7c";

fn team_id() -> Uuid {
    Uuid::parse_str(TEAM_ID).expect("valid team id")
}

fn invite_id() -> Uuid {
    Uuid::parse_str(INVITE_ID).expect("valid invite id")
}

fn bot_id() -> BotId {
    BotId::parse_uuid_str(BOT_ID).expect("valid bot id")
}

fn user_id(value: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(value.to_string()).expect("valid user id")
}

fn topic_events() -> Vec<(TeamTopicEvent, Value)> {
    vec![
        (
            TeamTopicEvent::Created(TeamCreatedMetadata {
                team_id: team_id(),
                name: "Acme".to_string(),
                slug: "acme".to_string(),
                owner: user_id("macro|owner@example.com"),
                enterprise: true,
                paid: true,
                auto_join_domain: Some("example.com".to_string()),
            }),
            json!({
                "event_type": "team.created",
                "metadata": {
                    "team_id": TEAM_ID,
                    "name": "Acme",
                    "slug": "acme",
                    "owner": "macro|owner@example.com",
                    "enterprise": true,
                    "paid": true,
                    "auto_join_domain": "example.com"
                }
            }),
        ),
        (
            TeamTopicEvent::Updated(TeamUpdatedMetadata {
                team_id: team_id(),
                actor_user_id: user_id("macro|admin@example.com"),
                name: Some("Acme Inc".to_string()),
                slug: None,
            }),
            json!({
                "event_type": "team.updated",
                "metadata": {
                    "team_id": TEAM_ID,
                    "actor_user_id": "macro|admin@example.com",
                    "name": "Acme Inc",
                    "slug": null
                }
            }),
        ),
        (
            TeamTopicEvent::Deleted(TeamDeletedMetadata {
                team_id: team_id(),
                actor_user_id: user_id("macro|owner@example.com"),
                member_user_ids: vec![
                    user_id("macro|owner@example.com"),
                    user_id("macro|member@example.com"),
                ],
                bot_ids: vec![bot_id()],
                owned_entities: vec![
                    OwnedEntityMetadata {
                        entity_type: RegisteredEntityType::AgentSession,
                        id: Uuid::parse_str(SESSION_ID).expect("valid session id"),
                        owner: Owner::Bot(bot_id()),
                    },
                    OwnedEntityMetadata {
                        entity_type: RegisteredEntityType::Project,
                        id: Uuid::parse_str(PROJECT_ID).expect("valid project id"),
                        owner: Owner::Team(team_id()),
                    },
                ],
            }),
            json!({
                "event_type": "team.deleted",
                "metadata": {
                    "team_id": TEAM_ID,
                    "actor_user_id": "macro|owner@example.com",
                    "member_user_ids": ["macro|owner@example.com", "macro|member@example.com"],
                    "bot_ids": [BOT_ID],
                    "owned_entities": [
                        {
                            "entity_type": "agent_session",
                            "id": SESSION_ID,
                            "owner": "bot|6d5e2c1b-3a4f-4b8e-9c7d-1e2f3a4b5c6d"
                        },
                        {
                            "entity_type": "project",
                            "id": PROJECT_ID,
                            "owner": TEAM_ID
                        }
                    ]
                }
            }),
        ),
        (
            TeamTopicEvent::InviteCreated(TeamInviteCreatedMetadata {
                team_id: team_id(),
                invite_id: invite_id(),
                email: "invitee@example.com".to_string(),
                invited_by: user_id("macro|admin@example.com"),
                team_name: Some("Acme".to_string()),
            }),
            json!({
                "event_type": "team.invite_created",
                "metadata": {
                    "team_id": TEAM_ID,
                    "invite_id": INVITE_ID,
                    "email": "invitee@example.com",
                    "invited_by": "macro|admin@example.com",
                    "team_name": "Acme"
                }
            }),
        ),
        (
            TeamTopicEvent::InviteRejected(TeamInviteRejectedMetadata {
                team_id: team_id(),
                invite_id: invite_id(),
                email: "invitee@example.com".to_string(),
                actor_user_id: user_id("macro|invitee@example.com"),
            }),
            json!({
                "event_type": "team.invite_rejected",
                "metadata": {
                    "team_id": TEAM_ID,
                    "invite_id": INVITE_ID,
                    "email": "invitee@example.com",
                    "actor_user_id": "macro|invitee@example.com"
                }
            }),
        ),
        (
            TeamTopicEvent::InviteRevoked(TeamInviteRevokedMetadata {
                team_id: team_id(),
                invite_id: invite_id(),
                email: "invitee@example.com".to_string(),
                actor_user_id: user_id("macro|admin@example.com"),
            }),
            json!({
                "event_type": "team.invite_revoked",
                "metadata": {
                    "team_id": TEAM_ID,
                    "invite_id": INVITE_ID,
                    "email": "invitee@example.com",
                    "actor_user_id": "macro|admin@example.com"
                }
            }),
        ),
        (
            TeamTopicEvent::MemberJoined(TeamMemberJoinedMetadata {
                team_id: team_id(),
                member_id: user_id("macro|member@example.com"),
                teammate_ids: vec![
                    user_id("macro|admin@example.com"),
                    user_id("macro|owner@example.com"),
                ],
                role: TeamRole::Member,
                join_method: TeamJoinMethod::InviteAccepted {
                    invite_id: invite_id(),
                    invited_by: user_id("macro|admin@example.com"),
                },
            }),
            json!({
                "event_type": "team.member_joined",
                "metadata": {
                    "team_id": TEAM_ID,
                    "member_id": "macro|member@example.com",
                    "teammate_ids": [
                        "macro|admin@example.com",
                        "macro|owner@example.com"
                    ],
                    "role": "member",
                    "join_method": {
                        "type": "invite_accepted",
                        "invite_id": INVITE_ID,
                        "invited_by": "macro|admin@example.com"
                    }
                }
            }),
        ),
        (
            TeamTopicEvent::MemberRemoved(TeamMemberRemovedMetadata {
                team_id: team_id(),
                member_id: user_id("macro|member@example.com"),
                removed_by: user_id("macro|admin@example.com"),
                role: TeamRole::Admin,
            }),
            json!({
                "event_type": "team.member_removed",
                "metadata": {
                    "team_id": TEAM_ID,
                    "member_id": "macro|member@example.com",
                    "removed_by": "macro|admin@example.com",
                    "role": "admin"
                }
            }),
        ),
        (
            TeamTopicEvent::MemberRoleChanged(TeamMemberRoleChangedMetadata {
                team_id: team_id(),
                actor_user_id: user_id("macro|owner@example.com"),
                member_id: user_id("macro|member@example.com"),
                role: TeamRole::Admin,
                previous_role: Some(TeamRole::Member),
            }),
            json!({
                "event_type": "team.member_role_changed",
                "metadata": {
                    "team_id": TEAM_ID,
                    "actor_user_id": "macro|owner@example.com",
                    "member_id": "macro|member@example.com",
                    "role": "admin",
                    "previous_role": "member"
                }
            }),
        ),
        (
            TeamTopicEvent::AutoJoinDomainToggled(TeamAutoJoinDomainToggledMetadata {
                team_id: team_id(),
                actor_user_id: user_id("macro|admin@example.com"),
                auto_join_domain: None,
            }),
            json!({
                "event_type": "team.auto_join_domain_toggled",
                "metadata": {
                    "team_id": TEAM_ID,
                    "actor_user_id": "macro|admin@example.com",
                    "auto_join_domain": null
                }
            }),
        ),
    ]
}

fn macro_events() -> Vec<TeamMacroEvent> {
    topic_events()
        .into_iter()
        .map(|(event, _)| match event {
            TeamTopicEvent::Created(metadata) => TeamMacroEvent::created(metadata),
            TeamTopicEvent::Updated(metadata) => TeamMacroEvent::updated(metadata),
            TeamTopicEvent::Deleted(metadata) => TeamMacroEvent::deleted(metadata),
            TeamTopicEvent::InviteCreated(metadata) => TeamMacroEvent::invite_created(metadata),
            TeamTopicEvent::InviteRejected(metadata) => TeamMacroEvent::invite_rejected(metadata),
            TeamTopicEvent::InviteRevoked(metadata) => TeamMacroEvent::invite_revoked(metadata),
            TeamTopicEvent::MemberJoined(metadata) => TeamMacroEvent::member_joined(metadata),
            TeamTopicEvent::MemberRemoved(metadata) => TeamMacroEvent::member_removed(metadata),
            TeamTopicEvent::MemberRoleChanged(metadata) => {
                TeamMacroEvent::member_role_changed(metadata)
            }
            TeamTopicEvent::AutoJoinDomainToggled(metadata) => {
                TeamMacroEvent::auto_join_domain_toggled(metadata)
            }
        })
        .collect()
}

#[test]
fn every_variant_has_exact_json_envelope() {
    let event_id = Uuid::parse_str(EVENT_ID).expect("valid event id");

    for (event, expected_payload) in topic_events() {
        let mut expected = expected_payload;
        let object = expected.as_object_mut().expect("expected object");
        object.insert("event_id".to_string(), json!(EVENT_ID));
        object.insert("schema_version".to_string(), json!(1));

        assert_eq!(
            serde_json::to_value(Event::with_event_id(event_id, event))
                .expect("serializable event"),
            expected
        );
    }
}

#[test]
fn every_variant_round_trips() {
    for original in macro_events() {
        let payload = serde_json::to_vec(original.event()).expect("serializable event");
        let decoded = TeamMacroEvent::decode(original.key(), &payload).expect("decodable event");

        assert_eq!(decoded.key(), TEAM_ID);
        assert_eq!(decoded.event(), original.event());
        assert_eq!(decoded.topic(), "macro.teams");
    }
}

#[test]
fn constructors_use_teams_topic_bare_uuid_key_and_schema_version_one() {
    for event in macro_events() {
        assert_eq!(event.key(), TEAM_ID);
        assert!(!event.key().starts_with("team|"));
        assert_eq!(event.topic(), "macro.teams");
        assert_eq!(event.event().schema_version, 1);
    }
}

#[test]
fn member_joined_defaults_missing_teammate_ids() {
    let payload = json!({
        "event_id": EVENT_ID,
        "schema_version": 1,
        "event_type": "team.member_joined",
        "metadata": {
            "team_id": TEAM_ID,
            "member_id": "macro|member@example.com",
            "role": "member",
            "join_method": { "type": "domain_auto_join" }
        }
    });

    let event: Event<TeamTopicEvent> =
        serde_json::from_value(payload).expect("legacy member_joined is decodable");
    match event.event {
        TeamTopicEvent::MemberJoined(metadata) => {
            assert!(metadata.teammate_ids.is_empty());
        }
        other => panic!("expected member_joined, got {other:?}"),
    }
}

#[test]
fn deleted_defaults_missing_bots_and_owned_entities() {
    let payload = json!({
        "event_id": EVENT_ID,
        "schema_version": 1,
        "event_type": "team.deleted",
        "metadata": {
            "team_id": TEAM_ID,
            "actor_user_id": "macro|owner@example.com",
            "member_user_ids": ["macro|owner@example.com"]
        }
    });

    let event: Event<TeamTopicEvent> =
        serde_json::from_value(payload).expect("legacy deleted is decodable");
    assert_eq!(
        event.event,
        TeamTopicEvent::Deleted(TeamDeletedMetadata {
            team_id: team_id(),
            actor_user_id: user_id("macro|owner@example.com"),
            member_user_ids: vec![user_id("macro|owner@example.com")],
            bot_ids: Vec::new(),
            owned_entities: Vec::new(),
        })
    );
}

#[test]
fn roles_and_join_methods_serialize_lowercase() {
    let invite_join = serde_json::to_value(TeamJoinMethod::InviteAccepted {
        invite_id: invite_id(),
        invited_by: user_id("macro|admin@example.com"),
    })
    .expect("serializable join method");
    let domain_join =
        serde_json::to_value(TeamJoinMethod::DomainAutoJoin).expect("serializable join method");

    assert_eq!(invite_join["type"], "invite_accepted");
    assert_eq!(domain_join, json!({ "type": "domain_auto_join" }));
    assert_eq!(serde_json::to_value(TeamRole::Member).unwrap(), "member");
    assert_eq!(serde_json::to_value(TeamRole::Admin).unwrap(), "admin");
    assert_eq!(serde_json::to_value(TeamRole::Owner).unwrap(), "owner");
}

#[test]
fn payloads_recursively_exclude_billing_fields() {
    let forbidden_terms = ["subscription", "customer", "stripe", "payment"];

    for event in macro_events() {
        let payload = serde_json::to_value(event.event()).expect("serializable event");
        assert_no_forbidden_fields(&payload, &forbidden_terms);
    }
}

fn assert_no_forbidden_fields(value: &Value, forbidden_terms: &[&str]) {
    match value {
        Value::Object(object) => {
            for (field, child) in object {
                let normalized_field = field.to_ascii_lowercase();
                for forbidden in forbidden_terms {
                    assert!(
                        !normalized_field.contains(forbidden),
                        "payload included forbidden field {field}"
                    );
                }
                assert_no_forbidden_fields(child, forbidden_terms);
            }
        }
        Value::Array(values) => {
            for child in values {
                assert_no_forbidden_fields(child, forbidden_terms);
            }
        }
        _ => {}
    }
}

/// The audience and public body each variant in [`topic_events`] declares,
/// in the same order.
fn public_expectations() -> Vec<(macro_event_broker_core::access::Audience, Value)> {
    use macro_event_broker_core::access::{Audience, MinTeamRole};

    let members = Audience::Team {
        team_id: team_id(),
        min_role: MinTeamRole::Member,
    };
    let admins = Audience::Team {
        team_id: team_id(),
        min_role: MinTeamRole::Admin,
    };
    vec![
        (
            members.clone(),
            json!({
                "event_type": "team.created",
                "metadata": {
                    "team_id": TEAM_ID,
                    "name": "Acme",
                    "slug": "acme",
                    "owner": "macro|owner@example.com"
                }
            }),
        ),
        (
            members.clone(),
            json!({
                "event_type": "team.updated",
                "metadata": {
                    "team_id": TEAM_ID,
                    "actor": "macro|admin@example.com",
                    "name": "Acme Inc",
                    "slug": null
                }
            }),
        ),
        (
            Audience::Snapshot {
                user_ids: vec![
                    user_id("macro|owner@example.com"),
                    user_id("macro|member@example.com"),
                ],
            },
            json!({ "event_type": "team.deleted", "metadata": { "team_id": TEAM_ID } }),
        ),
        (
            admins.clone(),
            json!({
                "event_type": "team.invite_created",
                "metadata": {
                    "team_id": TEAM_ID,
                    "invite_id": INVITE_ID,
                    "email": "invitee@example.com",
                    "invited_by": "macro|admin@example.com"
                }
            }),
        ),
        (
            admins.clone(),
            json!({
                "event_type": "team.invite_rejected",
                "metadata": {
                    "team_id": TEAM_ID,
                    "invite_id": INVITE_ID,
                    "email": "invitee@example.com",
                    "actor": "macro|invitee@example.com"
                }
            }),
        ),
        (
            admins.clone(),
            json!({
                "event_type": "team.invite_revoked",
                "metadata": {
                    "team_id": TEAM_ID,
                    "invite_id": INVITE_ID,
                    "email": "invitee@example.com",
                    "actor": "macro|admin@example.com"
                }
            }),
        ),
        (
            members.clone(),
            json!({
                "event_type": "team.member_joined",
                "metadata": {
                    "team_id": TEAM_ID,
                    "member_id": "macro|member@example.com",
                    "role": "member",
                    "join_method": "invite_accepted"
                }
            }),
        ),
        (
            Audience::Any(vec![
                members.clone(),
                Audience::Snapshot {
                    user_ids: vec![user_id("macro|member@example.com")],
                },
            ]),
            json!({
                "event_type": "team.member_removed",
                "metadata": {
                    "team_id": TEAM_ID,
                    "member_id": "macro|member@example.com",
                    "removed_by": "macro|admin@example.com",
                    "role": "admin"
                }
            }),
        ),
        (
            members,
            json!({
                "event_type": "team.member_role_changed",
                "metadata": {
                    "team_id": TEAM_ID,
                    "actor": "macro|owner@example.com",
                    "member_id": "macro|member@example.com",
                    "role": "admin",
                    "previous_role": "member"
                }
            }),
        ),
        (
            admins,
            json!({
                "event_type": "team.auto_join_domain_toggled",
                "metadata": {
                    "team_id": TEAM_ID,
                    "actor": "macro|admin@example.com",
                    "auto_join_domain": null
                }
            }),
        ),
    ]
}

#[test]
fn every_variant_declares_its_audience_and_thin_public_body() {
    use macro_event_broker_core::access::EventAccess as _;
    use macro_event_broker_core::access::{Access, EntityRef, EntityType, Stage};

    let events = topic_events();
    let expectations = public_expectations();
    assert_eq!(events.len(), expectations.len());
    for ((event, wire), (audience, body)) in events.into_iter().zip(expectations) {
        let Access::Public(public) = event.access().expect("valid access") else {
            panic!("{} must be public", wire["event_type"]);
        };
        assert_eq!(public.name, wire["event_type"]);
        assert_eq!(public.stage, Stage::Preview);
        assert_eq!(public.entity, EntityRef::new(EntityType::Team, TEAM_ID));
        assert_eq!(public.audience, audience, "{}", public.name);
        assert_eq!(
            serde_json::to_value(public.payload.as_ref()).unwrap(),
            body,
            "{}",
            public.name
        );
    }
}

#[test]
fn only_admin_events_carry_an_email_address() {
    use macro_event_broker_core::access::EventAccess as _;
    use macro_event_broker_core::access::{Access, Audience, MinTeamRole};

    for (event, _) in topic_events() {
        let Ok(Access::Public(public)) = event.access() else {
            panic!("public");
        };
        let body = serde_json::to_value(public.payload.as_ref()).unwrap();
        let admin_only = matches!(
            public.audience,
            Audience::Team {
                min_role: MinTeamRole::Admin,
                ..
            }
        );
        assert_eq!(
            body["metadata"].get("email").is_some(),
            admin_only && public.name.starts_with("team.invite_"),
            "{}",
            public.name
        );
        assert!(body["metadata"].get("teammate_ids").is_none());
        assert!(body["metadata"].get("member_user_ids").is_none());
    }
}
