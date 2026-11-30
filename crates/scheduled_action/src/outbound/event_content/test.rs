use chrono::{TimeZone, Utc};
use document_sub_type::DocumentSubType;
use email::domain::models::ParsedLabel;
use messages::domain::models::{BotSenderProfile, MessageParent};
use model_owner::Owner;
use models_properties::{DataType, PropertyOwner};
use properties::PropertyOptionInfo;

use super::*;

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap()
}

fn event(name: &str, message_id: Option<Uuid>) -> EventReference {
    serde_json::from_value(json!({
        "event_id": macro_uuid::generate_uuid_v7(),
        "event_name": name,
        "entity_id": macro_uuid::generate_uuid_v7(),
        "message_id": message_id,
    }))
    .unwrap()
}

fn email() -> ParsedMessage {
    let at = Utc.with_ymd_and_hms(2026, 10, 5, 9, 30, 0).unwrap();
    ParsedMessage {
        draft_generation: 0,
        db_id: Uuid::nil(),
        link_id: Uuid::nil(),
        thread_db_id: Uuid::nil(),
        subject: Some("Invoice #42".into()),
        snippet: Some("Please find attached".into()),
        from: Some(ContactInfo {
            email: "billing@vendor.com".into(),
            name: Some("Vendor Billing".into()),
            photo_url: Some("https://example.com/p.png".into()),
        }),
        to: vec![ContactInfo {
            email: "owner@example.com".into(),
            name: None,
            photo_url: None,
        }],
        cc: Vec::new(),
        bcc: vec![ContactInfo {
            email: "hidden@example.com".into(),
            name: None,
            photo_url: None,
        }],
        labels: vec![ParsedLabel {
            id: None,
            provider_id: "INBOX".into(),
            name: "Inbox".into(),
        }],
        body_parsed: Some("Your invoice for October is $420.".into()),
        body_text: Some("full text with quoted replies".into()),
        body_html_sanitized: None,
        body_macro: None,
        body_replyless: None,
        internal_date_ts: Some(at),
        sent_at: None,
        is_read: false,
        is_starred: false,
        is_sent: false,
        is_draft: false,
        has_attachments: true,
        created_at: at,
        updated_at: at,
    }
}

#[test]
fn emails_carry_headers_and_the_reply_free_body_but_not_bcc() {
    assert_eq!(
        email_json(&email()),
        json!({
            "subject": "Invoice #42",
            "from": {"name": "Vendor Billing", "email": "billing@vendor.com"},
            "to": [{"name": null, "email": "owner@example.com"}],
            "cc": [],
            "received_at": "2026-10-05T09:30:00Z",
            "labels": ["Inbox"],
            "has_attachments": true,
            "body": "Your invoice for October is $420.",
        })
    );
    let mut snippet_only = email();
    snippet_only.body_parsed = None;
    snippet_only.body_text = None;
    assert_eq!(email_json(&snippet_only)["body"], "Please find attached");
}

#[test]
fn envelope_names_the_event_and_the_owner() {
    let event = event("email.message_received", Some(Uuid::nil()));
    let value = envelope(&owner(), &event, json!({"email": {"subject": "Hi"}}));
    assert_eq!(value["event"], "email.message_received");
    assert_eq!(value["routine_owner"], "owner@example.com");
    assert_eq!(value["email"], json!({"subject": "Hi"}));
    assert_eq!(
        value["occurred_at"],
        serde_json::to_value(event.published_at()).unwrap()
    );
}

#[test]
fn long_text_is_cut_on_a_character_boundary() {
    assert_eq!(truncate("short"), "short");
    let long = "é".repeat(MAX_TEXT_CHARS + 10);
    let cut = truncate(&long);
    assert_eq!(cut.chars().count(), MAX_TEXT_CHARS + 1);
    assert!(cut.ends_with('…'));
}

fn message(content: &str) -> Message {
    let at = Utc.with_ymd_and_hms(2026, 10, 5, 9, 30, 0).unwrap();
    Message {
        kind: messages::domain::models::MessageKind::Message,
        id: Uuid::nil(),
        parent: MessageParent::Channel(Uuid::nil()),
        thread_id: None,
        sender_id: "macro|sender@example.com".to_owned().try_into().unwrap(),
        guest_name: None,
        imported_author: None,
        bot_profile: None,
        mentions: Vec::new(),
        triggered_via: None,
        triggered_by: None,
        content: content.into(),
        created_at: at,
        updated_at: at,
        edited_at: None,
        deleted_at: None,
        attachments: Vec::new(),
        reactions: Vec::new(),
    }
}

#[test]
fn channel_messages_are_plain_text_from_their_sender() {
    let value = message_json(&message("Can someone review the Q3 plan?"));
    assert_eq!(value["sender"], "sender@example.com");
    assert_eq!(value["text"], "Can someone review the Q3 plan?");
    assert_eq!(value["edited"], false);

    let mut bot = message("Deploy finished");
    bot.bot_profile = Some(BotSenderProfile {
        name: "CI".into(),
        avatar_url: None,
    });
    assert_eq!(message_json(&bot)["sender"], "CI");
}

#[test]
fn a_message_says_whether_it_is_a_reply_and_which_post_started_its_thread() {
    let mut root = message("Launch plan");
    root.id = Uuid::now_v7();
    let value = message_json(&root);
    assert_eq!(value["is_reply"], false);
    assert_eq!(value["root_id"], json!(root.id));

    let mut reply = message("Looks good");
    reply.id = Uuid::now_v7();
    reply.thread_id = Some(root.id);
    let value = message_json(&reply);
    assert_eq!(value["is_reply"], true);
    assert_eq!(value["root_id"], json!(root.id));

    // A root stored with itself as its thread is still a top-level post.
    root.thread_id = Some(root.id);
    assert_eq!(message_json(&root)["is_reply"], false);
}

/// Routines written before `root_id` read `thread_id`, set on every message.
#[test]
fn thread_id_keeps_its_old_value_for_routines_that_read_it() {
    let mut root = message("Launch plan");
    root.id = Uuid::now_v7();
    assert_eq!(message_json(&root)["thread_id"], json!(root.id));

    let mut reply = message("Looks good");
    reply.id = Uuid::now_v7();
    reply.thread_id = Some(root.id);
    assert_eq!(message_json(&reply)["thread_id"], json!(root.id));
}

fn channel() -> ChannelMetadata {
    ChannelMetadata {
        channel_type: ChannelType::Public,
        channel_name: "design-feedback".into(),
        named: true,
    }
}

fn thread(root: &Message) -> MessageThread {
    MessageThread {
        state: messages::domain::models::ThreadState {
            root_id: root.id,
            user_id: "macro|sender@example.com".into(),
            resolved: false,
            anchor: None,
            created_at: root.created_at,
            updated_at: root.created_at,
            deleted_at: None,
        },
        root: root.clone(),
        replies: Vec::new(),
    }
}

#[test]
fn a_reply_carries_the_post_that_started_its_thread() {
    let mut root = message("Launch plan");
    root.id = Uuid::now_v7();
    let mut reply = message("Looks good");
    reply.id = Uuid::now_v7();
    reply.thread_id = Some(root.id);
    let event = event("channel.message_posted", Some(reply.id));
    let content = |thread| EventContent::Channel {
        channel: channel(),
        message: Some(ChannelMessage {
            message: reply.clone(),
            thread,
        }),
    };

    let value = content_json(&event, &content(Some(thread(&root))));
    assert_eq!(value["message"]["is_reply"], true);
    assert_eq!(value["thread_parent"]["text"], "Launch plan");
    assert_eq!(value["thread_parent"]["is_reply"], false);
    assert_eq!(value["thread_parent"]["root_id"], json!(root.id));

    // Once the post that started the thread is deleted, the reply still says it is one.
    root.deleted_at = Some(root.created_at);
    let value = content_json(&event, &content(Some(thread(&root))));
    assert!(value.get("thread_parent").is_none());
    assert_eq!(value["message"]["is_reply"], true);
}

#[test]
fn a_deleted_message_says_only_that_it_is_unavailable() {
    let event = event("channel.message_posted", Some(Uuid::now_v7()));
    let value = content_json(
        &event,
        &EventContent::Channel {
            channel: channel(),
            message: None,
        },
    );
    assert!(value["message"]["unavailable"].is_string());
    assert!(value["message"].get("is_reply").is_none());
    assert!(value.get("thread_parent").is_none());
}

#[test]
fn every_message_names_its_sender() {
    let mut guest = message("Joining from the lobby");
    guest.sender_id = "guest|01928f3e-6a2b-7c3d-8e4f-00000000e7a1"
        .to_owned()
        .try_into()
        .unwrap();
    assert!(message_json(&guest)["sender"].is_string());
    guest.guest_name = Some("Visitor".into());
    assert_eq!(message_json(&guest)["sender"], "Visitor");
}

fn task() -> DocumentBasic {
    DocumentBasic {
        document_id: Uuid::nil().to_string(),
        document_name: "Login page crashes on Safari".into(),
        owner: Owner::User(owner()),
        file_type: Some("md".into()),
        sub_type: Some(DocumentSubType::Task),
        branched_from_id: None,
        branched_from_version_id: None,
        document_family_id: None,
        project_id: None,
        deleted_at: None,
    }
}

fn select(name: &str, options: &[&str], selected: usize) -> EntityPropertyInfo {
    let options: Vec<_> = options
        .iter()
        .enumerate()
        .map(|(index, label)| PropertyOptionInfo {
            id: macro_uuid::generate_uuid_v7(),
            display_order: index as i32,
            value: PropertyOptionValue::String((*label).into()),
        })
        .collect();
    let value = options
        .get(selected)
        .map(|option| PropertyValue::SelectOption(vec![option.id]));
    EntityPropertyInfo {
        property_definition_id: macro_uuid::generate_uuid_v7(),
        owner: PropertyOwner::System,
        display_name: name.into(),
        data_type: DataType::SelectString,
        is_multi_select: false,
        is_system: true,
        value,
        options,
    }
}

#[test]
fn tasks_show_option_labels_and_skip_unset_properties() {
    let mut unset = select("Assignee", &["A"], 0);
    unset.value = None;
    let mut due = select("Due", &[], 0);
    due.data_type = DataType::Date;
    due.value = Some(PropertyValue::Date(
        models_properties::shared::DateValue::new(
            Utc.with_ymd_and_hms(2026, 10, 9, 0, 0, 0).unwrap(),
        ),
    ));
    let properties = [
        select("Status", &["Todo", "In progress", "Done"], 1),
        select("Priority", &["Low", "High"], 1),
        unset,
        due,
    ];

    assert_eq!(
        document_json(
            &task(),
            &properties,
            Some("Steps: open login on Safari 17.")
        ),
        json!({
            "kind": "task",
            "name": "Login page crashes on Safari",
            "file_type": "md",
            "deleted": false,
            "properties": {
                "Status": ["In progress"],
                "Priority": ["High"],
                "Due": "2026-10-09T00:00:00Z",
            },
            "content": "Steps: open login on Safari 17.",
        })
    );
}

#[test]
fn calls_show_who_joined_and_what_they_said() {
    use call::domain::models::{CallRecordParticipant, CallRecordTranscriptSegment};
    let at = Utc.with_ymd_and_hms(2026, 10, 8, 14, 0, 0).unwrap();
    let record = CallRecord {
        discussion: call::domain::models::CallDiscussion::CallChat {
            call_id: Uuid::nil(),
        },
        call_id: Uuid::nil(),
        channel_id: None,
        room_name: Some("room".into()),
        created_by: "macro|owner@example.com".into(),
        started_at: at,
        ended_at: Some(at + chrono::Duration::minutes(30)),
        duration_ms: Some(1_800_000),
        egress_id: None,
        recording_started_at: None,
        recording_key: Some("private/recording.mp4".into()),
        preview_key: None,
        recording_url: None,
        recording_preview_url: None,
        channel_name: None,
        custom_name: Some("Acme renewal".into()),
        summary: Some("Acme will renew if we ship SSO.".into()),
        team_share_access_level: None,
        share_with_team: false,
        is_active: false,
        status: None,
        user_access_level: None,
        viewer_has_declined: false,
        participants: vec![CallRecordParticipant {
            user_id: "macro|owner@example.com".into(),
            joined_at: at,
            left_at: None,
        }],
        guests: Vec::new(),
        transcript: vec![CallRecordTranscriptSegment {
            transcript_id: Uuid::nil(),
            segment_id: None,
            speaker_id: "macro|owner@example.com".into(),
            diarized_speaker_id: None,
            content: "When do you need SSO?".into(),
            started_at: at,
            ended_at: None,
            sequence_num: 0,
        }],
        source: None,
    };

    let event = event("call.ended", None);
    let value = envelope(
        &owner(),
        &event,
        content_json(&event, &EventContent::Call(Some(record))),
    );
    assert_eq!(value["event"], "call.ended");
    assert_eq!(
        value["call"],
        json!({
            "title": "Acme renewal",
            "channel": null,
            "started_at": "2026-10-08T14:00:00Z",
            "ended_at": "2026-10-08T14:30:00Z",
            "participants": ["owner@example.com"],
            "summary": "Acme will renew if we ship SSO.",
            "transcript": ["owner@example.com: When do you need SSO?"],
            "transcript_omitted": false,
        })
    );
    assert_eq!(
        content_json(&event, &EventContent::Call(None))["call"],
        json!({"unavailable": "the call record is no longer available"})
    );
}

#[test]
fn deleted_documents_say_so_without_content() {
    let mut document = task();
    document.sub_type = None;
    document.deleted_at = Some(Utc::now());
    let value = document_json(&document, &[], None);
    assert_eq!(value["kind"], "document");
    assert_eq!(value["deleted"], true);
    assert_eq!(value["content"], Value::Null);
}

#[test]
fn a_json_webhook_body_reaches_code_parsed_and_other_text_as_text() {
    use crate::domain::event_trigger::EventId;
    use crate::domain::webhook::HookId;

    let delivered = |body: &str, content_type: Option<&str>| {
        let event = EventReference::webhook(
            EventId::try_from(macro_uuid::generate_uuid_v7()).unwrap(),
            WebhookDelivery::new(HookId::generate(), body, content_type, None),
        );
        let content = EventContent::Webhook(Box::new(event.webhook_delivery().unwrap().clone()));
        content_json(&event, &content)
    };
    assert_eq!(
        delivered(
            r#"{"alert": {"severity": "high", "hosts": ["a", "b"]}}"#,
            Some("application/json"),
        ),
        json!({"webhook": {
            "content_type": "application/json",
            "json": {"alert": {"severity": "high", "hosts": ["a", "b"]}},
        }})
    );
    // JSON is read as JSON whatever the sender called it.
    assert_eq!(
        delivered("[1, 2]", Some("text/plain"))["webhook"]["json"],
        json!([1, 2])
    );
    assert_eq!(
        delivered("status: failed", None),
        json!({"webhook": {"content_type": null, "json": null, "body": "status: failed"}})
    );
}
