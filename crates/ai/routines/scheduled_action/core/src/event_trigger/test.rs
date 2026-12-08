use super::*;
use serde_json::{Value, json};

const ENTITY_ID: &str = "01900000-0000-7000-8000-000000000001";
const OTHER_ID: &str = "01900000-0000-7000-8000-000000000002";
const EVENT_ID: &str = "01900000-0000-7000-8000-000000000003";
const HUMAN: &str = "macro|human@example.com";
const BOT: &str = "bot|01900000-0000-7000-8000-000000000004";

fn metadata() -> Value {
    json!({
        "document_id": ENTITY_ID, "owner": HUMAN, "actor": HUMAN,
        "actor_user_id": HUMAN, "document_name": "Example", "file_type": "md",
        "share_permission_updated": false, "source_document_id": OTHER_ID,
        "reason": "edited", "channel_id": ENTITY_ID, "message_id": OTHER_ID,
        "sender": HUMAN, "channel_type": "public", "participant_user_ids": [HUMAN],
        "content": "Untrusted content must not survive normalization",
        "mentions": [], "attachments": [],
        "mentioned": {"entity_type": "user", "entity_id": HUMAN},
        "created_at": "2024-01-01T00:00:00Z", "updated_at": "2024-01-01T00:00:00Z",
        "added_by": HUMAN, "added_user_ids": [HUMAN],
        "removed_by": HUMAN, "removed_user_ids": [HUMAN]
    })
}

fn incoming(name: &str, mut metadata: Value) -> IncomingEvent {
    // Updates encode a FileTypeUpdate, unlike the other document events.
    if name == "document.updated" {
        metadata["file_type"] = Value::Null;
    }
    let payload = if name.starts_with("document.") {
        let value = json!({"event_type": name, "metadata": metadata});
        EventPayload::Document(serde_json::from_value(value).unwrap())
    } else if let Some(message_name) = message_event_name(name) {
        EventPayload::Message(message_fact(message_name, metadata))
    } else {
        let value = json!({"event_type": name, "metadata": metadata});
        EventPayload::Channel(serde_json::from_value(value).unwrap())
    };
    IncomingEvent {
        event_id: Uuid::parse_str(EVENT_ID).unwrap(),
        schema_version: 1,
        routine_id: None,
        cascade: None,
        agent_correlation_id: None,
        payload,
    }
}

/// Channel message triggers arrive on `macro.messages` under these names.
fn message_event_name(trigger: &str) -> Option<&'static str> {
    match trigger {
        "channel.message_posted" => Some("message.posted"),
        "channel.mentioned" => Some("message.mentioned"),
        "channel.message_patched" => Some("message.patched"),
        "channel.message_attachment_created" => Some("message.attachment_created"),
        _ => None,
    }
}

fn message_fact(name: &str, mut metadata: Value) -> MessageFact {
    if metadata.get("parent").is_none() {
        metadata["parent"] = json!({"type": "channel", "id": metadata["channel_id"]});
    }
    metadata["root_id"] = metadata["message_id"].clone();
    let value = json!({"event_type": name, "metadata": metadata});
    match serde_json::from_value(value).unwrap() {
        messages_core::events::MessageTopicEvent::Posted(data) => MessageFact::Posted(data),
        messages_core::events::MessageTopicEvent::Mentioned(data) => MessageFact::Mentioned(data),
        messages_core::events::MessageTopicEvent::Patched(data) => MessageFact::Patched(data),
        messages_core::events::MessageTopicEvent::AttachmentCreated(data) => {
            MessageFact::AttachmentCreated(data)
        }
        _ => MessageFact::Other,
    }
}

#[test]
fn message_facts_on_other_parents_never_trigger() {
    for name in [
        "channel.message_posted",
        "channel.mentioned",
        "channel.message_patched",
        "channel.message_attachment_created",
    ] {
        let mut data = metadata();
        data["parent"] = json!({"type": "document", "id": "document-1"});
        assert_eq!(
            incoming(name, data).normalize(),
            Err(EventRejection::UnsupportedEvent)
        );
    }
}

fn filters(value: Value) -> EventFilters {
    serde_json::from_value(value).unwrap()
}

#[test]
fn all_allowlisted_human_events_normalize_to_minimal_context() {
    for name in [
        "document.created",
        "document.updated",
        "channel.created",
        "channel.message_posted",
        "channel.mentioned",
        "channel.message_patched",
        "channel.message_attachment_created",
    ] {
        let event = incoming(name, metadata()).normalize().unwrap();
        assert_eq!(event.event_name().as_str(), name);
        assert_eq!(event.entity_id().unwrap().to_string(), ENTITY_ID);
        assert_eq!(
            event.message_id().is_some(),
            name.starts_with("channel.") && name != "channel.created"
        );
        let encoded = serde_json::to_value(&event).unwrap();
        assert!(encoded.get("content").is_none());
        assert!(encoded.get("actor").is_none());
        assert_eq!(
            serde_json::from_value::<EventReference>(encoded).unwrap(),
            event
        );
    }
}

const ASKER: &str = "macro|asker@example.com";

/// Every channel and document trigger, with the field naming who acted.
const AUTHORED: [(&str, &str); 7] = [
    ("document.created", "actor"),
    ("document.updated", "actor"),
    ("document.deleted", "actor"),
    ("channel.created", "actor"),
    ("channel.message_posted", "sender"),
    ("channel.mentioned", "sender"),
    ("channel.message_attachment_created", "actor"),
];

#[test]
fn agent_and_bot_changes_start_routines_like_a_persons() {
    // An autonomous bot, an agent working for someone, and one working for
    // the person who owns the routine: normalization takes them all, and
    // admission decides per routine.
    for (name, field) in AUTHORED {
        for for_whom in [None, Some(ASKER), Some(HUMAN)] {
            let mut data = metadata();
            data[field] = json!(BOT);
            if let Some(user) = for_whom {
                data["on_behalf_of"] = json!(user);
                data["triggered_by"] = json!(user);
            }
            let event = incoming(name, data);
            assert_eq!(
                event.normalize().map(|event| event.event_name().as_str()),
                Ok(name),
                "{name} by a bot for {for_whom:?}"
            );
            assert!(event.automated(), "{name}");
            assert_eq!(event.agent_acting_for(), for_whom, "{name}");
        }
    }
}

#[test]
fn a_persons_change_is_not_automated_and_no_agents() {
    for (name, _) in AUTHORED {
        let event = incoming(name, metadata());
        assert!(event.normalize().is_ok(), "{name}");
        assert!(!event.automated(), "{name}");
        assert_eq!(event.agent_acting_for(), None, "{name}");
    }
}

#[test]
fn guests_and_call_participants_start_no_routine() {
    for sender in [
        "guest|01900000-0000-7000-8000-000000000005",
        "participant:01900000-0000-7000-8000-000000000005",
    ] {
        for (name, field) in [
            ("channel.message_posted", "sender"),
            ("channel.mentioned", "sender"),
            ("channel.message_patched", "actor"),
            ("channel.message_attachment_created", "actor"),
        ] {
            let mut data = metadata();
            data[field] = json!(sender);
            assert_eq!(
                incoming(name, data).normalize(),
                Err(EventRejection::UnsafeAttribution),
                "{name} by {sender}"
            );
        }
    }
}

#[test]
fn an_agents_silent_post_waits_for_its_finished_reply() {
    // A "thinking…" placeholder, or a step posted as the agent works.
    let mut data = metadata();
    data["sender"] = json!(BOT);
    data["silent"] = json!(true);
    assert_eq!(
        incoming("channel.message_posted", data.clone()).normalize(),
        Err(EventRejection::UnsupportedEvent)
    );
    // A person's silent post is still their post.
    data["sender"] = json!(HUMAN);
    assert!(incoming("channel.message_posted", data).normalize().is_ok());
}

#[test]
fn an_agents_finished_reply_is_a_new_post() {
    let mut reply = metadata();
    reply["sender"] = json!(BOT);
    reply["triggered_by"] = json!(ASKER);
    reply["parent"] = json!({"type": "channel", "id": ENTITY_ID});
    reply["root_id"] = reply["message_id"].clone();
    let mut data = metadata();
    data["actor"] = json!(BOT);
    data["completed_reply"] = reply;
    let event = incoming("channel.message_patched", data.clone());
    let normalized = event.normalize().unwrap();
    assert_eq!(normalized.event_name(), EventName::ChannelMessagePosted);
    assert_eq!(normalized.message_id().unwrap().to_string(), OTHER_ID);
    assert!(event.automated());
    assert_eq!(event.agent_acting_for(), Some(ASKER));

    // The agent rewriting its reply as it works is no edit of note.
    data.as_object_mut().unwrap().remove("completed_reply");
    assert_eq!(
        incoming("channel.message_patched", data).normalize(),
        Err(EventRejection::UnsupportedEvent)
    );
}

#[test]
fn a_bots_mention_from_a_producer_without_triggered_by_is_admitted() {
    // Facts published before `triggered_by` was carried have no such key.
    let mut data = metadata();
    data["sender"] = json!(BOT);
    data.as_object_mut().unwrap().remove("triggered_by");
    let event = incoming("channel.mentioned", data);
    assert!(event.normalize().is_ok());
    assert_eq!(event.agent_acting_for(), None);
}

#[test]
fn a_persons_triggered_by_names_no_agent() {
    // Only a bot's post is made for someone.
    let mut data = metadata();
    data["triggered_by"] = json!(ASKER);
    let event = incoming("channel.message_posted", data);
    assert!(event.normalize().is_ok());
    assert_eq!(event.agent_acting_for(), None);
    assert!(!event.automated());
}

#[test]
fn missing_creation_attribution_starts_nothing() {
    let mut data = metadata();
    data.as_object_mut().unwrap().remove("actor");
    assert_eq!(
        incoming("document.created", data.clone()).normalize(),
        Err(EventRejection::UnsafeAttribution)
    );
    assert!(
        incoming("document.updated", data.clone())
            .normalize()
            .is_ok()
    );
    // An agent's change with only the person it worked for.
    data["on_behalf_of"] = json!(ASKER);
    for name in ["document.created", "document.updated"] {
        let event = incoming(name, data.clone());
        assert!(event.normalize().is_ok(), "{name}");
        assert_eq!(event.agent_acting_for(), Some(ASKER));
    }
}

#[test]
fn a_routines_writes_normalize_and_are_automated() {
    // Posted by a person, with no agent attribution: a routine operating as
    // its owner. Only the routine stamp on the event tells it apart, and
    // admission keeps it from starting that routine.
    let mut posted = incoming("channel.message_posted", metadata());
    posted.routine_id = Some(Uuid::from_u128(5));
    assert!(posted.normalize().is_ok());
    assert!(posted.automated());
    assert_eq!(posted.agent_acting_for(), None);
}

#[test]
fn update_prefers_explicit_actor_and_requires_a_fallback_when_absent() {
    let mut data = metadata();
    data["actor_user_id"] = Value::Null;
    assert!(
        incoming("document.updated", data.clone())
            .normalize()
            .is_ok()
    );
    data["actor"] = Value::Null;
    assert_eq!(
        incoming("document.updated", data).normalize(),
        Err(EventRejection::UnsafeAttribution)
    );
    let mut data = metadata();
    data["actor_user_id"] = json!("macro|other@example.com");
    assert!(incoming("document.updated", data).normalize().is_ok());
}

#[test]
fn every_non_allowlisted_variant_is_rejected() {
    for name in [
        "document.content_uploaded",
        "document.sync_content_updated",
        "document.purged",
        "document.copied",
        "document.interaction",
        "channel.updated",
        "channel.deleted",
        "channel.participant_added",
        "channel.participant_removed",
    ] {
        assert_eq!(
            incoming(name, metadata()).normalize(),
            Err(EventRejection::UnsupportedEvent)
        );
        assert!(serde_json::from_value::<EventName>(json!(name)).is_err());
    }
    for name in ["message.deleted", "message.attachment_removed"] {
        let event = IncomingEvent {
            event_id: Uuid::parse_str(EVENT_ID).unwrap(),
            schema_version: 1,
            routine_id: None,
            cascade: None,
            agent_correlation_id: None,
            payload: EventPayload::Message(message_fact(name, metadata())),
        };
        assert_eq!(event.normalize(), Err(EventRejection::UnsupportedEvent));
    }
    assert!(serde_json::from_value::<EventName>(json!("document.future_event")).is_err());
    assert!(serde_json::from_value::<EventName>(json!("document.*")).is_err());
}

#[test]
fn validates_schema_identity_and_document_uuid() {
    let mut event = incoming("document.updated", metadata());
    for version in [0, 2, 255] {
        event.schema_version = version;
        assert_eq!(event.normalize(), Err(EventRejection::UnsupportedSchema));
    }
    event.schema_version = 1;
    for id in [
        "00000000-0000-0000-0000-000000000000",
        "01900000-0000-4000-8000-000000000003",
        "01900000-0000-7000-0000-000000000003",
    ] {
        event.event_id = Uuid::parse_str(id).unwrap();
        assert_eq!(event.normalize(), Err(EventRejection::InvalidIdentity));
    }
    let mut data = metadata();
    data["document_id"] = json!("not-a-uuid");
    assert_eq!(
        incoming("document.created", data).normalize(),
        Err(EventRejection::InvalidEntityId)
    );
}

#[test]
fn matching_is_same_filter_and_empty_ids_match_nothing() {
    let event = incoming("document.created", metadata())
        .normalize()
        .unwrap();
    let activation = event.published_at();
    let separate = filters(json!([
        {"events": ["document.created"], "ids": [OTHER_ID]},
        {"events": ["document.updated"], "ids": [ENTITY_ID]}
    ]));
    assert!(!separate.matches(&event, activation));
    for ids in [Value::Null, json!([ENTITY_ID])] {
        assert!(
            filters(json!([{"events": ["document.created"], "ids": ids}]))
                .matches(&event, activation)
        );
    }
    assert!(filters(json!([{"events": ["document.created"]}])).matches(&event, activation));
    assert!(
        !filters(json!([{"events": ["document.created"], "ids": []}])).matches(&event, activation)
    );
}

#[test]
fn duplicates_do_not_multiply_matches_and_pre_activation_events_do_not_match() {
    let event = incoming("document.created", metadata())
        .normalize()
        .unwrap();
    let filter =
        json!({"events": ["document.created", "document.created"], "ids": [ENTITY_ID, ENTITY_ID]});
    let filters = filters(json!([filter, filter]));
    assert_eq!(filters.as_slice().len(), 1);
    assert_eq!(filters.as_slice()[0].events().len(), 1);
    assert_eq!(filters.as_slice()[0].ids().unwrap().len(), 1);
    assert!(filters.matches(&event, event.published_at()));
    assert!(filters.matches(
        &event,
        event.published_at() - chrono::Duration::milliseconds(1)
    ));
    assert!(!filters.matches(
        &event,
        event.published_at() + chrono::Duration::milliseconds(1)
    ));
}

#[test]
fn filter_validation_cannot_be_bypassed_by_deserialization() {
    for value in [
        json!([]),
        json!([{"events": []}]),
        json!([{"events": ["document.copied"]}]),
        json!([{"events": ["document.created"], "ids": ["invalid"]}]),
        json!([{"events": ["document.created"], "unexpected": true}]),
        json!(vec![
            json!({"events": ["document.created"]});
            MAX_FILTERS + 1
        ]),
        json!([{"events": vec!["document.created"; MAX_EVENTS_PER_FILTER + 1]}]),
        json!([{"events": ["document.created"], "ids": vec![ENTITY_ID; MAX_IDS_PER_FILTER + 1]}]),
    ] {
        assert!(serde_json::from_value::<EventFilters>(value).is_err());
    }
    assert!(serde_json::from_value::<EventFilters>(json!([
        {"events": vec!["document.created"; MAX_EVENTS_PER_FILTER], "ids": vec![ENTITY_ID; MAX_IDS_PER_FILTER]}
    ])).is_ok());
}

#[test]
fn stored_context_cannot_bypass_identity_or_message_shape_validation() {
    let event = incoming("channel.message_posted", metadata())
        .normalize()
        .unwrap();
    let mut stored = serde_json::to_value(event).unwrap();
    stored["message_id"] = Value::Null;
    assert!(serde_json::from_value::<EventReference>(stored.clone()).is_err());
    stored["event_name"] = json!("document.created");
    assert!(serde_json::from_value::<EventReference>(stored.clone()).is_ok());
    stored["event_id"] = json!("01900000-0000-4000-8000-000000000003");
    assert!(serde_json::from_value::<EventReference>(stored).is_err());
}

#[test]
fn run_revisions_claim_tokens_and_page_sizes_are_validated() {
    use crate::event_runs::{ClaimToken, ConfigurationRevision, EventRunState, PageSize};

    assert_eq!(ConfigurationRevision::INITIAL.next().unwrap().get(), 2);
    for value in [0, -1] {
        assert!(serde_json::from_value::<ConfigurationRevision>(json!(value)).is_err());
    }
    assert!(
        ConfigurationRevision::try_from(i64::MAX)
            .unwrap()
            .next()
            .is_err()
    );
    let first = ClaimToken::generate();
    let second = ClaimToken::generate();
    assert_ne!(first, second);
    assert_eq!(
        serde_json::from_value::<ClaimToken>(serde_json::to_value(first).unwrap()).unwrap(),
        first
    );
    assert!(ClaimToken::try_from(Uuid::nil()).is_err());
    assert!(PageSize::try_from(0).is_err());
    assert!(PageSize::try_from(PageSize::MAX + 1).is_err());
    assert_eq!(
        PageSize::try_from(PageSize::MAX).unwrap().get(),
        PageSize::MAX
    );
    assert!(serde_json::from_value::<EventRunState>(json!({"state": "retry_scheduled"})).is_err());
}

#[test]
fn tagged_trigger_round_trips_and_rejects_conflicting_fields() {
    for value in [
        json!({"type": "cron", "schedule": "0 0 9 * * *", "timezone": "UTC"}),
        json!({"type": "events", "filters": [{"events": ["document.created"]}]}),
    ] {
        let trigger: ActionTrigger = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(trigger).unwrap(), value);
    }
    assert!(serde_json::from_value::<ActionTrigger>(json!({"type": "events", "filters": [{"events": ["document.created"]}], "schedule": "0 0 9 * * *"})).is_err());
}

#[test]
fn multiple_triggers_preserve_event_filters_and_choose_the_next_schedule() {
    let trigger: ActionTrigger = serde_json::from_value(serde_json::json!({
        "type": "multiple",
        "triggers": [
            {"type":"cron", "schedule":"0 0 9 * * *", "timezone":"UTC"},
            {"type":"cron", "schedule":"0 0 17 * * *", "timezone":"UTC"},
            {"type":"events", "filters":[{"events":["channel.message_posted"]}]}
        ]
    }))
    .unwrap();
    let after = chrono::DateTime::parse_from_rfc3339("2040-01-01T10:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    assert_eq!(
        trigger.next_run_after(after).unwrap().to_rfc3339(),
        "2040-01-01T17:00:00+00:00"
    );
    assert_eq!(
        trigger.event_filters().unwrap().as_slice()[0].events(),
        &[EventName::ChannelMessagePosted]
    );
    assert!(trigger.has_schedule());
}

#[test]
fn schedules_use_the_zones_2026_rules() {
    // These zones stopped changing clocks in 2026 (IANA tzdata 2026b–2026e).
    for (timezone, next) in [
        ("America/Edmonton", "2026-11-02T15:00:00+00:00"),
        ("America/Inuvik", "2026-11-02T15:00:00+00:00"),
        ("America/Vancouver", "2026-11-02T16:00:00+00:00"),
        ("America/Winnipeg", "2026-11-02T14:00:00+00:00"),
    ] {
        let trigger: ActionTrigger = serde_json::from_value(
            json!({"type": "cron", "schedule": "0 0 9 * * *", "timezone": timezone}),
        )
        .unwrap();
        let after = chrono::DateTime::parse_from_rfc3339("2026-11-01T20:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        assert_eq!(
            trigger.next_run_after(after).unwrap().to_rfc3339(),
            next,
            "{timezone}"
        );
    }
}

#[test]
fn event_groups_must_be_combined_and_external_webhooks_are_rejected() {
    let events = serde_json::json!({"type":"events", "filters":[{"events":["document.created"]}]});
    assert!(
        serde_json::from_value::<ActionTrigger>(
            serde_json::json!({"type":"multiple", "triggers":[events.clone(),events]})
        )
        .is_err()
    );
    assert!(
        serde_json::from_value::<ActionTrigger>(serde_json::json!({"type":"webhook"})).is_err()
    );
}

fn property_event(name: &str, metadata: Value) -> IncomingEvent {
    IncomingEvent {
        event_id: Uuid::parse_str(EVENT_ID).unwrap(),
        schema_version: 1,
        routine_id: None,
        cascade: None,
        agent_correlation_id: None,
        payload: EventPayload::Property(
            serde_json::from_value(json!({
                "event_type": name, "metadata": metadata
            }))
            .unwrap(),
        ),
    }
}

fn property_metadata() -> Value {
    json!({
        "entity_property_id": OTHER_ID, "entity_id": ENTITY_ID,
        "entity_type": "TASK", "property_definition_id": SystemPropertyKey::STATUS_UUID,
        "actor": HUMAN, "actor_user_id": HUMAN,
        "value": {"type": "SelectOption", "value": [OTHER_ID]},
        "previous_value": null, "updated_at": "2024-01-01T00:00:00Z"
    })
}

#[test]
fn document_lifecycle_distinguishes_tasks() {
    let mut data = metadata();
    assert_eq!(
        incoming("document.created", data.clone())
            .normalize()
            .unwrap()
            .event_name(),
        EventName::DocumentCreated
    );
    assert_eq!(
        incoming("document.deleted", data.clone())
            .normalize()
            .unwrap()
            .event_name(),
        EventName::DocumentDeleted
    );
    data["sub_type"] = json!("task");
    assert_eq!(
        incoming("document.created", data.clone())
            .normalize()
            .unwrap()
            .event_name(),
        EventName::TaskCreated
    );
    assert_eq!(
        incoming("document.deleted", data.clone()).normalize(),
        Err(EventRejection::UnsupportedEvent)
    );
    data["actor"] = json!(BOT);
    assert_eq!(
        incoming("document.created", data)
            .normalize()
            .unwrap()
            .event_name(),
        EventName::TaskCreated
    );
}

#[test]
fn task_changes_match_specific_and_any_property_selectors() {
    for (property, name) in [
        (SystemPropertyKey::STATUS_UUID, EventName::TaskStatusChanged),
        (
            SystemPropertyKey::PRIORITY_UUID,
            EventName::TaskPriorityChanged,
        ),
        (
            SystemPropertyKey::DUE_DATE_UUID,
            EventName::TaskPropertyChanged,
        ),
    ] {
        let mut data = property_metadata();
        data["property_definition_id"] = json!(property);
        for source in ["entity_property.updated", "entity_property.deleted"] {
            let event = property_event(source, data.clone()).normalize().unwrap();
            assert_eq!(event.event_name(), name);
            let any = EventFilter::new(vec![EventName::TaskPropertyChanged], None).unwrap();
            assert!(any.accepts(&event));
            let other_task =
                EventFilter::new(vec![name], Some(vec![Uuid::parse_str(OTHER_ID).unwrap()]))
                    .unwrap();
            assert!(!other_task.accepts(&event));
            let stored = serde_json::to_value(&event).unwrap();
            assert_eq!(stored.as_object().unwrap().len(), 5);
            assert_eq!(
                serde_json::from_value::<EventReference>(stored).unwrap(),
                event
            );
        }
    }
    let event = property_event("entity_properties.cleared", property_metadata())
        .normalize()
        .unwrap();
    assert_eq!(event.event_name(), EventName::TaskPropertyChanged);
}

#[test]
fn property_changes_ignore_other_entities_and_noops_but_take_bot_writes() {
    let original = property_metadata();
    for kind in ["DOCUMENT", "PROJECT", "INITIATIVE", "THREAD"] {
        let mut data = original.clone();
        data["entity_type"] = json!(kind);
        assert_eq!(
            property_event("entity_property.updated", data).normalize(),
            Err(EventRejection::UnsupportedEvent)
        );
    }
    let mut data = original.clone();
    data["previous_value"] = data["value"].clone();
    assert_eq!(
        property_event("entity_property.updated", data).normalize(),
        Err(EventRejection::UnsupportedEvent)
    );
    for field in ["actor", "on_behalf_of"] {
        let mut data = original.clone();
        data[field] = json!(if field == "actor" { BOT } else { ASKER });
        for source in [
            "entity_property.updated",
            "entity_property.deleted",
            "entity_properties.cleared",
        ] {
            let event = property_event(source, data.clone());
            assert!(event.normalize().is_ok(), "{source} {field}");
            assert!(event.automated(), "{source} {field}");
            assert_eq!(
                event.agent_acting_for(),
                (field == "on_behalf_of").then_some(ASKER)
            );
        }
    }
}

fn unattributed_status_change() -> Value {
    let mut data = property_metadata();
    data["actor"] = json!(null);
    data["actor_user_id"] = json!(null);
    data
}

fn github_source() -> Value {
    json!({
        "type": "github_pull_request",
        "url": "https://github.com/my-org/my-repo/pull/42",
        "account": {"id": "444", "login": "someone-else"}
    })
}

#[test]
fn a_status_change_from_github_needs_no_macro_actor() {
    let mut data = unattributed_status_change();
    data["source"] = github_source();

    let event = property_event("entity_property.updated", data)
        .normalize()
        .unwrap();

    assert_eq!(event.event_name(), EventName::TaskStatusChanged);
    assert_eq!(
        event.change_source(),
        Some(&serde_json::from_value(github_source()).unwrap())
    );
    let stored = serde_json::to_value(&event).unwrap();
    assert_eq!(
        serde_json::from_value::<EventReference>(stored).unwrap(),
        event
    );
}

#[test]
fn an_unattributed_status_change_with_no_source_stays_ignored() {
    assert_eq!(
        property_event("entity_property.updated", unattributed_status_change()).normalize(),
        Err(EventRejection::UnsafeAttribution)
    );
}

#[test]
fn a_github_source_only_opens_status_changes() {
    let mut data = unattributed_status_change();
    data["source"] = github_source();
    data["property_definition_id"] = json!(SystemPropertyKey::PRIORITY_UUID);

    assert_eq!(
        property_event("entity_property.updated", data).normalize(),
        Err(EventRejection::UnsafeAttribution)
    );
}

#[test]
fn a_github_status_change_by_an_agent_still_counts_but_not_a_guests() {
    for (field, value) in [("actor", BOT), ("on_behalf_of", ASKER)] {
        let mut data = unattributed_status_change();
        data["source"] = github_source();
        data[field] = json!(value);

        assert!(
            property_event("entity_property.updated", data)
                .normalize()
                .is_ok()
        );
    }
    let mut data = unattributed_status_change();
    data["source"] = github_source();
    data["actor"] = json!("guest|01900000-0000-7000-8000-000000000005");
    assert_eq!(
        property_event("entity_property.updated", data).normalize(),
        Err(EventRejection::UnsafeAttribution)
    );
}

#[test]
fn mention_trigger_is_only_for_the_mentioned_user() {
    let owner = MacroUserIdStr::parse_from_str(HUMAN).unwrap();
    let other = MacroUserIdStr::parse_from_str("macro|other@example.com").unwrap();
    let event = incoming("channel.mentioned", metadata());
    assert!(event.is_for_owner(&owner));
    assert!(!event.is_for_owner(&other));
    let mut data = metadata();
    data["mentioned"]["entity_type"] = json!("document");
    assert_eq!(
        incoming("channel.mentioned", data).normalize(),
        Err(EventRejection::UnsupportedEvent)
    );
}

fn call_event(event_type: &str, participants: &[&str]) -> IncomingEvent {
    IncomingEvent {
        event_id: Uuid::parse_str(EVENT_ID).unwrap(),
        schema_version: 1,
        routine_id: None,
        cascade: None,
        agent_correlation_id: None,
        payload: EventPayload::Call(
            serde_json::from_value(json!({
                "event_type": event_type, "metadata": {
                    "call_id": ENTITY_ID, "channel_id": OTHER_ID, "created_by": HUMAN,
                    "created_at": "2024-01-01T00:00:00Z", "recording_enabled": true,
                    "started_at": "2024-01-01T00:00:00Z", "ended_at": "2024-01-01T00:30:00Z",
                    "duration_ms": 1_800_000, "participant_count": participants.len(),
                    "participants": participants, "has_recording": true,
                    "archive_reason": "last_participant_left", "ai_name_generated": false
                }
            }))
            .unwrap(),
        ),
    }
}

#[test]
fn started_calls_keep_only_ids_and_belong_to_who_created_them() {
    let event = call_event("call.started", &[]);
    let normalized = event.normalize().unwrap();
    assert_eq!(normalized.event_name(), EventName::CallStarted);
    assert_eq!(normalized.entity_type(), EventEntityType::Call);
    assert_eq!(normalized.entity_id().unwrap().to_string(), ENTITY_ID);
    assert_eq!(normalized.message_id(), None);
    let stored = serde_json::to_string(&normalized).unwrap();
    assert!(!stored.contains("example.com"));
    assert!(!stored.contains(OTHER_ID));

    assert!(event.is_for_owner(&MacroUserIdStr::parse_from_str(HUMAN).unwrap()));
    assert!(
        !event.is_for_owner(&MacroUserIdStr::parse_from_str("macro|other@example.com").unwrap())
    );
}

#[test]
fn ended_calls_keep_only_ids_and_belong_to_the_people_who_joined() {
    let event = call_event("call.record_archived", &[HUMAN, "macro|guest@example.com"]);
    let normalized = event.normalize().unwrap();
    assert_eq!(normalized.event_name(), EventName::CallEnded);
    assert_eq!(normalized.entity_type(), EventEntityType::Call);
    assert_eq!(normalized.entity_id().unwrap().to_string(), ENTITY_ID);
    assert_eq!(normalized.message_id(), None);
    let stored = serde_json::to_string(&normalized).unwrap();
    assert!(!stored.contains("example.com"));
    assert!(!stored.contains(OTHER_ID));

    assert!(event.is_for_owner(&MacroUserIdStr::parse_from_str(HUMAN).unwrap()));
    assert!(
        !event.is_for_owner(&MacroUserIdStr::parse_from_str("macro|other@example.com").unwrap())
    );
    assert_eq!(
        call_event("call.record_archived", &[]).normalize(),
        Err(EventRejection::UnsafeAttribution)
    );
    for name in ["call.record_summarized", "call.recording_ready"] {
        assert_eq!(
            call_event(name, &[HUMAN]).normalize(),
            Err(EventRejection::UnsupportedEvent)
        );
    }
}

#[test]
fn email_receipts_keep_only_ids_and_exclude_spam_and_backfills() {
    use email_core::events::ThreadBackfilledMetadata;
    let owner = MacroUserIdStr::parse_from_str(HUMAN).unwrap();
    let mut event = IncomingEvent {
        event_id: Uuid::parse_str(EVENT_ID).unwrap(),
        schema_version: 1,
        routine_id: None,
        cascade: None,
        agent_correlation_id: None,
        payload: EventPayload::Email(
            serde_json::from_value(json!({
                "event_type":"email.message_received", "metadata": {
                    "link_id": OTHER_ID, "owner": HUMAN, "message_id": OTHER_ID,
                    "provider_message_id": "provider-msg", "thread_id": ENTITY_ID,
                    "provider_thread_id": "provider-thread", "is_new_thread": false,
                    "subject": "private subject", "from_email": "private@example.com",
                    "to_emails": [], "attachment_count": 0, "is_spam_or_trash": false
                }
            }))
            .unwrap(),
        ),
    };
    let normalized = event.normalize().unwrap();
    assert_eq!(normalized.event_name(), EventName::EmailMessageReceived);
    assert_eq!(normalized.entity_type(), EventEntityType::EmailThread);
    let stored = serde_json::to_string(&normalized).unwrap();
    assert!(!stored.contains("private"));
    assert!(!stored.contains("provider"));
    assert!(event.is_for_owner(&owner));
    assert!(
        !event.is_for_owner(&MacroUserIdStr::parse_from_str("macro|other@example.com").unwrap())
    );
    if let EventPayload::Email(EmailTopicEvent::MessageReceived(ref mut data)) = event.payload {
        data.is_spam_or_trash = true;
    }
    assert_eq!(event.normalize(), Err(EventRejection::UnsupportedEvent));
    event.payload = EventPayload::Email(EmailTopicEvent::ThreadBackfilled(
        ThreadBackfilledMetadata {
            link_id: Uuid::parse_str(OTHER_ID).unwrap(),
            owner,
            thread_id: Uuid::parse_str(ENTITY_ID).unwrap(),
        },
    ));
    assert_eq!(event.normalize(), Err(EventRejection::UnsupportedEvent));
}

#[test]
fn github_stands_alone_and_only_it_takes_a_payload_match() {
    let parse = |filter: serde_json::Value| serde_json::from_value::<EventFilter>(filter);

    assert!(parse(json!({ "events": ["github"], "github": {} })).is_ok());
    assert!(
        parse(json!({
            "events": ["github"],
            "github": {},
            "match": [{ "path": ["status"], "equals": "failed" }],
        }))
        .is_ok()
    );
    // Generic webhooks are not a trigger.
    assert!(parse(json!({ "events": ["webhook.received"] })).is_err());
    // A github filter names which deliveries; nothing else takes a selector.
    assert!(parse(json!({ "events": ["github"] })).is_err());
    // GitHub does not combine with Macro events or entity ids.
    assert!(parse(json!({ "events": ["github", "document.created"], "github": {} })).is_err());
    assert!(parse(json!({ "events": ["github"], "github": {}, "ids": [] })).is_err());
    // Macro events are read again at dispatch; they have no payload to match.
    assert!(
        parse(json!({
            "events": ["document.created"],
            "match": [{ "path": ["name"], "equals": "x" }],
        }))
        .is_err()
    );
}

#[test]
fn github_deliveries_normalize_with_their_payload_and_reject_odd_names() {
    let incoming = |event: &str| IncomingEvent {
        event_id: macro_uuid::generate_uuid_v7(),
        schema_version: 1,
        routine_id: None,
        cascade: None,
        agent_correlation_id: None,
        payload: EventPayload::Github(github_core::broker::GithubWebhookTopicEvent::Received(
            serde_json::from_value(json!({
                "event": event,
                "installation_id": 5,
                "payload": { "ref": "refs/heads/main" },
            }))
            .unwrap(),
        )),
    };

    let event = incoming("push").normalize().unwrap();
    assert_eq!(event.event_name(), EventName::Github);
    assert_eq!(event.entity_id(), None);
    let stored = serde_json::to_value(&event).unwrap();
    assert_eq!(
        serde_json::from_value::<EventReference>(stored).unwrap(),
        event
    );
    assert_eq!(
        incoming("Not-An-Event").normalize(),
        Err(EventRejection::UnsupportedEvent)
    );
}

#[test]
fn once_fires_at_its_time_and_never_after() {
    let trigger: ActionTrigger =
        serde_json::from_value(json!({"type": "once", "at": "2040-01-01T10:00:02Z"})).unwrap();
    assert_eq!(
        serde_json::to_value(&trigger).unwrap(),
        json!({"type": "once", "at": "2040-01-01T10:00:02Z"})
    );
    let at = "2040-01-01T10:00:02Z".parse::<DateTime<Utc>>().unwrap();
    let before = "2040-01-01T10:00:00Z".parse::<DateTime<Utc>>().unwrap();
    let after = "2040-01-01T10:00:03Z".parse::<DateTime<Utc>>().unwrap();
    assert!(trigger.has_schedule());
    assert_eq!(trigger.next_run_after(before), Some(at));
    assert_eq!(trigger.next_run_after(at), None);
    assert_eq!(trigger.next_run_after(after), None);
    assert_eq!(trigger.first_run_at(before, |_| false), Some(at));
    // A time that has already passed when saved is due now, unless it ran.
    assert_eq!(trigger.first_run_at(after, |_| false), Some(at));
    assert_eq!(trigger.first_run_at(after, |_| true), None);
    assert!(
        serde_json::from_value::<ActionTrigger>(json!({"type": "once", "at": "tomorrow"})).is_err()
    );
    assert!(serde_json::from_value::<ActionTrigger>(json!({"type": "once"})).is_err());
}

#[test]
fn once_inside_multiple_runs_before_later_schedules_and_then_yields_to_them() {
    let trigger: ActionTrigger = serde_json::from_value(json!({
        "type": "multiple",
        "triggers": [
            {"type": "cron", "schedule": "0 0 17 * * *", "timezone": "UTC"},
            {"type": "once", "at": "2040-01-01T10:00:02Z"},
            {"type": "events", "filters": [{"events": ["document.created"]}]}
        ]
    }))
    .unwrap();
    let before = "2040-01-01T10:00:00Z".parse::<DateTime<Utc>>().unwrap();
    let after = "2040-01-01T10:00:03Z".parse::<DateTime<Utc>>().unwrap();
    assert_eq!(
        trigger.next_run_after(before).unwrap().to_rfc3339(),
        "2040-01-01T10:00:02+00:00"
    );
    assert_eq!(
        trigger.next_run_after(after).unwrap().to_rfc3339(),
        "2040-01-01T17:00:00+00:00"
    );
    assert_eq!(
        trigger.first_run_at(after, |_| false).unwrap().to_rfc3339(),
        "2040-01-01T10:00:02+00:00"
    );
    assert!(trigger.event_filters().is_some());
}

const COMPLETED: &str = "00000001-0000-0000-0002-000000000004";
const IN_PROGRESS: &str = "00000001-0000-0000-0002-000000000002";

fn status_changed(value: &str, previous: &str) -> EventReference {
    let mut data = property_metadata();
    data["value"] = json!({"type": "SelectOption", "value": [value]});
    data["previous_value"] = json!({"type": "SelectOption", "value": [previous]});
    property_event("entity_property.updated", data)
        .normalize()
        .unwrap()
}

fn property_filter(events: Value, definition: Uuid, values: Value) -> EventFilter {
    serde_json::from_value(json!({
        "events": events,
        "property": {"definitionId": definition, "values": values}
    }))
    .unwrap()
}

#[test]
fn property_selector_matches_the_value_a_change_adds() {
    let completed = property_filter(
        json!(["task.status_changed"]),
        SystemPropertyKey::STATUS_UUID,
        json!([COMPLETED]),
    );
    assert!(completed.accepts(&status_changed(COMPLETED, IN_PROGRESS)));
    assert!(!completed.accepts(&status_changed(IN_PROGRESS, COMPLETED)));

    let any_status = property_filter(
        json!(["task.status_changed"]),
        SystemPropertyKey::STATUS_UUID,
        json!([]),
    );
    assert!(any_status.accepts(&status_changed(IN_PROGRESS, COMPLETED)));

    let priority = property_filter(
        json!(["task.property_changed"]),
        SystemPropertyKey::PRIORITY_UUID,
        json!([]),
    );
    assert!(!priority.accepts(&status_changed(COMPLETED, IN_PROGRESS)));
}

#[test]
fn property_selector_matches_only_people_newly_assigned() {
    let alice = "macro|alice@example.com";
    let bob = "macro|bob@example.com";
    let assignees = |ids: &[&str]| {
        let references: Vec<Value> = ids
            .iter()
            .map(|id| json!({"entity_id": id, "entity_type": "USER"}))
            .collect();
        json!({"type": "EntityReference", "value": references})
    };
    let mut data = property_metadata();
    data["property_definition_id"] = json!(SystemPropertyKey::ASSIGNEES_UUID);
    data["value"] = assignees(&[alice, bob]);
    data["previous_value"] = assignees(&[alice]);
    let event = property_event("entity_property.updated", data)
        .normalize()
        .unwrap();

    let watching = |person: &str| {
        property_filter(
            json!(["task.property_changed"]),
            SystemPropertyKey::ASSIGNEES_UUID,
            json!([person]),
        )
    };
    assert!(watching(bob).accepts(&event));
    assert!(!watching(alice).accepts(&event));
}

#[test]
fn property_selector_rejects_events_that_cannot_report_its_property() {
    let parse = |events: Value, definition: Uuid| {
        serde_json::from_value::<EventFilter>(json!({
            "events": events,
            "property": {"definitionId": definition}
        }))
    };
    assert!(
        parse(
            json!(["task.status_changed"]),
            SystemPropertyKey::STATUS_UUID
        )
        .is_ok()
    );
    assert!(
        parse(
            json!(["task.property_changed"]),
            SystemPropertyKey::STATUS_UUID
        )
        .is_ok()
    );
    assert!(
        parse(
            json!(["task.priority_changed"]),
            SystemPropertyKey::STATUS_UUID
        )
        .is_err()
    );
    assert!(parse(json!(["task.created"]), SystemPropertyKey::STATUS_UUID).is_err());
    assert!(parse(json!(["document.created"]), SystemPropertyKey::STATUS_UUID).is_err());
}

#[test]
fn property_change_survives_storage_only_for_routines_that_test_it() {
    let event = status_changed(COMPLETED, IN_PROGRESS);
    let stored: EventReference =
        serde_json::from_value(serde_json::to_value(&event).unwrap()).unwrap();
    assert_eq!(stored, event);

    let testing = EventFilters::try_from(vec![property_filter(
        json!(["task.status_changed"]),
        SystemPropertyKey::STATUS_UUID,
        json!([COMPLETED]),
    )])
    .unwrap();
    assert_eq!(testing.run_event(&event), event);

    let plain = EventFilters::try_from(vec![
        EventFilter::new(vec![EventName::TaskStatusChanged], None).unwrap(),
    ])
    .unwrap();
    let kept = serde_json::to_value(plain.run_event(&event)).unwrap();
    assert!(kept.get("property_change").is_none());
}

#[test]
fn a_condition_applies_only_to_the_filter_whose_property_value_matched() {
    let filter = |value: &str, condition: Option<&str>| {
        serde_json::from_value::<EventFilter>(json!({
            "events": ["task.status_changed"],
            "property": {"definitionId": SystemPropertyKey::STATUS_UUID, "values": [value]},
            "condition": condition
        }))
        .unwrap()
    };
    let filters = EventFilters::try_from(vec![
        filter(COMPLETED, None),
        filter(IN_PROGRESS, Some("Is this a bug report?")),
    ])
    .unwrap();
    assert_eq!(
        filters.condition_requirement(&status_changed(COMPLETED, IN_PROGRESS)),
        ConditionRequirement::Unconditional
    );
    assert!(matches!(
        filters.condition_requirement(&status_changed(IN_PROGRESS, COMPLETED)),
        ConditionRequirement::AnyOf(_)
    ));
}

const INBOX: &str = "01900000-0000-7000-8000-000000000005";
const OTHER_INBOX: &str = "01900000-0000-7000-8000-000000000006";

fn received_in(inbox: &str) -> EventReference {
    IncomingEvent {
        event_id: Uuid::parse_str(EVENT_ID).unwrap(),
        schema_version: 1,
        routine_id: None,
        cascade: None,
        agent_correlation_id: None,
        payload: EventPayload::Email(
            serde_json::from_value(json!({
                "event_type":"email.message_received", "metadata": {
                    "link_id": inbox, "owner": HUMAN, "message_id": OTHER_ID,
                    "provider_message_id": "provider-msg", "thread_id": ENTITY_ID,
                    "provider_thread_id": "provider-thread", "is_new_thread": false,
                    "subject": "subject", "from_email": "sender@example.com",
                    "to_emails": [], "attachment_count": 0, "is_spam_or_trash": false
                }
            }))
            .unwrap(),
        ),
    }
    .normalize()
    .unwrap()
}

#[test]
fn an_inbox_filter_matches_only_mail_into_the_inboxes_it_names() {
    let event = received_in(INBOX);
    let activation = event.published_at();
    let picking = |inboxes: Value| {
        filters(json!([{"events": ["email.message_received"], "inboxes": inboxes}]))
    };
    assert!(filters(json!([{"events": ["email.message_received"]}])).matches(&event, activation));
    assert!(picking(json!([OTHER_INBOX, INBOX])).matches(&event, activation));
    assert!(!picking(json!([OTHER_INBOX])).matches(&event, activation));
    // Intake tells mail only the picked inboxes turned away from other misses.
    assert!(picking(json!([OTHER_INBOX])).turn_away_only_for_inbox(&event, activation));
    assert!(!picking(json!([INBOX])).turn_away_only_for_inbox(&event, activation));
    assert!(
        !filters(json!([{"events": ["document.created"]}]))
            .turn_away_only_for_inbox(&event, activation)
    );
    let later = activation + chrono::Duration::seconds(1);
    assert!(!picking(json!([OTHER_INBOX])).turn_away_only_for_inbox(&event, later));
    // No inboxes is every inbox, as no ids is every thread.
    for every in [Value::Null, json!([])] {
        let every = picking(every);
        assert_eq!(every.as_slice()[0].inboxes(), None);
        assert!(every.matches(&event, activation));
    }
    let deduped = picking(json!([OTHER_INBOX, INBOX, OTHER_INBOX]));
    assert_eq!(
        deduped.as_slice()[0].inboxes().unwrap(),
        [INBOX, OTHER_INBOX].map(|id| Uuid::parse_str(id).unwrap())
    );
}

#[test]
fn an_inbox_filter_is_only_for_received_or_labeled_mail_alone_in_its_filter() {
    for value in [
        json!([{"events": ["document.created"], "inboxes": [INBOX]}]),
        json!([{"events": ["email.message_received", "document.created"], "inboxes": [INBOX]}]),
        json!([{"events": ["email.message_received", "email.labeled"], "inboxes": [INBOX]}]),
        json!([{"events": ["email.message_received"], "inboxes": ["invalid"]}]),
        json!([{
            "events": ["email.message_received"],
            "inboxes": vec![INBOX; MAX_INBOXES_PER_FILTER + 1]
        }]),
    ] {
        assert!(serde_json::from_value::<EventFilters>(value).is_err());
    }
    assert!(
        serde_json::from_value::<EventFilters>(json!([{
            "events": ["email.message_received"],
            "inboxes": vec![INBOX; MAX_INBOXES_PER_FILTER]
        }]))
        .is_ok()
    );
}

#[test]
fn no_run_keeps_the_inbox_and_a_run_of_a_routine_that_picks_one_still_starts() {
    let event = received_in(INBOX);
    let picking = filters(json!([{"events": ["email.message_received"], "inboxes": [INBOX]}]));
    let every = filters(json!([{"events": ["email.message_received"]}]));
    for routine in [&picking, &every] {
        let kept = serde_json::to_value(routine.run_event(&event)).unwrap();
        // The stored form older replicas read, with no key they'd reject.
        assert!(kept.get("inbox").is_none(), "{kept}");
        let stored: EventReference = serde_json::from_value(kept).unwrap();
        assert_eq!(stored, routine.run_event(&event));
        // What a run keeps still matches when the run is about to start.
        assert!(routine.matches(&stored, event.published_at()));
    }
    // Admission still turns away mail into an inbox the routine didn't pick.
    assert!(!picking.matches(&received_in(OTHER_INBOX), event.published_at()));

    let mut mail = serde_json::to_value(&event).unwrap();
    mail["inbox"] = json!(INBOX);
    assert!(serde_json::from_value::<EventReference>(mail).is_err());
    let mut document = serde_json::to_value(
        incoming("document.created", metadata())
            .normalize()
            .unwrap(),
    )
    .unwrap();
    document["inbox"] = json!(INBOX);
    assert!(serde_json::from_value::<EventReference>(document).is_err());
}

mod email_labels;
