use super::*;
use hmac::Mac;
use sha2::Sha256;

#[test]
fn unsubscribe_url_keeps_gateway_prefix() {
    let url = signing::append_path(
        NotificationServiceUrl::default_for_environment(Environment::Production)
            .parse_url()
            .unwrap(),
        "/user_notifications/preferences/email-digest-notification/disable",
    );
    assert_eq!(
        url.as_str(),
        "https://gateway.macro.com/notification/user_notifications/preferences/email-digest-notification/disable"
    );
}

#[test]
fn digest_logo_keeps_the_png_aspect_ratio() {
    let unsubscribe_url = SignedUrl::new(
        NotificationServiceUrl::default_for_environment(Environment::Production)
            .parse_url()
            .unwrap(),
        Hmac::<Sha256>::new_from_slice(b"test-secret").unwrap(),
    );
    let html = DigestTemplate {
        notifs: Vec::new(),
        num_truncated: 0,
        total_count: 0,
        unsubscribe_url,
    }
    .render()
    .unwrap();
    let html = html.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(html.contains(
        r#"src="https://static-file-service.macro.com/file/b911aba9-94a6-435c-aa16-8404739f13b0" width="54" height="36""#
    ));
}

#[test]
fn digest_escapes_nameless_mention_placeholders() {
    use model_notifications::{
        ChannelMessageSendMetadata, ChannelType, CommonChannelMetadata, NotificationTitle,
    };

    let event = NotifEvent::ChannelMessageSend(ChannelMessageSendMetadata {
        sender: None,
        sender_display_name: Some("Helper Bot".to_string()),
        message_content: r#"Filed <m-document-mention>{"documentId":"t1","documentName":"","blockName":"task","blockParams":{}}</m-document-mention>"#.to_string(),
        message_id: "m1".to_string(),
        has_attachments: false,
        common: CommonChannelMetadata {
            channel_type: ChannelType::Team,
            channel_name: "AI Team".to_string(),
        },
        sender_profile_picture_url: None,
    });
    let notif = NotifPreview {
        created_at: Utc::now(),
        title: event.format_title(None).unwrap(),
        body: event.format_body(None).unwrap(),
    };
    assert_eq!(notif.body, "Filed <task>");

    let html = DigestTemplate {
        notifs: vec![notif],
        num_truncated: 0,
        total_count: 1,
        unsubscribe_url: SignedUrl::new(
            NotificationServiceUrl::default_for_environment(Environment::Production)
                .parse_url()
                .unwrap(),
            Hmac::<Sha256>::new_from_slice(b"test-secret").unwrap(),
        ),
    }
    .render()
    .unwrap();
    assert!(html.contains("Filed &#60;task&#62;"));
    assert!(!html.contains("<task>"));
}

#[test]
fn signed_unsubscribe_roundtrips_against_request_url() {
    let secret = Hmac::<Sha256>::new_from_slice(b"test-secret").unwrap();
    let mut unsigned = signing::append_path(
        NotificationServiceUrl::default_for_environment(Environment::Production)
            .parse_url()
            .unwrap(),
        "/user_notifications/preferences/email-digest-notification/disable",
    );
    unsigned
        .query_pairs_mut()
        .append_pair("id", "macro|user@example.com");
    let signed = SignedUrl::new(unsigned, secret.clone());

    let reconstructed =
        signing::public_request_url("https", "gateway.macro.com", signed.as_ref().path()).unwrap();
    let mut to_verify = reconstructed;
    to_verify.set_query(signed.as_ref().query());

    assert!(SignedUrl::verify(to_verify, secret).is_some());
    assert!(
        signed
            .as_ref()
            .as_str()
            .contains("/notification/user_notifications/")
    );
}

fn render_one(notif: NotifPreview) -> String {
    let html = DigestTemplate {
        notifs: vec![notif],
        num_truncated: 0,
        total_count: 1,
        unsubscribe_url: SignedUrl::new(
            NotificationServiceUrl::default_for_environment(Environment::Production)
                .parse_url()
                .unwrap(),
            Hmac::<Sha256>::new_from_slice(b"test-secret").unwrap(),
        ),
    }
    .render()
    .unwrap();
    html.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn digest_keeps_a_bodys_lines_apart() {
    use model_notifications::{ChannelMessageReactionMetadata, ChannelType, CommonChannelMetadata};

    let event = NotifEvent::ChannelMessageReaction(ChannelMessageReactionMetadata {
        thread_id: None,
        message_id: "m1".to_string(),
        message_content: "Release branch is cut".to_string(),
        emoji: "🎉".to_string(),
        common: CommonChannelMetadata {
            channel_type: ChannelType::Public,
            channel_name: "eng".to_string(),
        },
        sender_profile_picture_url: None,
    });
    let html = render_one(NotifPreview {
        created_at: Utc::now(),
        title: "dave".to_string(),
        body: event.format_body(None).unwrap(),
    });
    assert!(
        html.contains("Reacted 🎉 to: “Release branch is cut”<br />#eng"),
        "{html}"
    );
}

#[test]
fn digest_drops_a_bodys_blank_lines() {
    let html = render_one(NotifPreview {
        created_at: Utc::now(),
        title: "dave".to_string(),
        body: format!("first{}second\n \n", "\n".repeat(200)),
    });
    assert!(html.contains("first<br />second </p>"), "{html}");
    // One between the two lines, one in the footer.
    assert_eq!(html.matches("<br />").count(), 2, "{html}");
}

#[test]
fn digest_previews_replies_and_attachment_only_messages() {
    // As the digest reads them: stored metadata, which the queue serialized.
    let reply: NotifEvent = serde_json::from_value(serde_json::json!({
        "tag": "channel_message_reply",
        "content": {
            "threadId": "t1",
            "messageId": "m2",
            "userId": "macro|reply.sender@example.com",
            "messageContent": "<m-reply-target>{\"parent\":{\"type\":\"channel\",\"id\":\"c1\"},\"targetMessageId\":\"m1\",\"targetThreadId\":\"m1\",\"displayText\":\"Can someone check the deploy?\",\"senderId\":\"macro|someone@example.com\"}</m-reply-target>\n\nOn it, rolling back now",
            "hasAttachments": false,
            "channelType": "team",
            "channelName": "eng",
        },
    }))
    .unwrap();
    let image: NotifEvent = serde_json::from_value(serde_json::json!({
        "tag": "channel_message_send",
        "content": {
            "sender": "macro|image.sender@example.com",
            "messageContent": "",
            "messageId": "m3",
            "hasAttachments": true,
            "channelType": "team",
            "channelName": "eng",
        },
    }))
    .unwrap();

    for (event, body) in [
        (reply, "On it, rolling back now"),
        (image, "Sent an attachment"),
    ] {
        let html = render_one(NotifPreview {
            created_at: Utc::now(),
            title: event.format_title(None).unwrap(),
            body: event.format_body(None).unwrap(),
        });
        assert!(html.contains(&format!("{body} </p>")), "{html}");
        assert!(!html.contains("m-reply-target"), "{html}");
    }
}

#[test]
fn digest_keeps_a_message_with_a_bare_angle_bracket() {
    use entity_kind::EntityType;
    use model_notifications::{ChannelMessageSendMetadata, ChannelType, CommonChannelMetadata};
    use notification_core::models::{Notification, NotificationState, TaggedContent};

    let event = ChannelMessageSendMetadata {
        sender: None,
        sender_display_name: Some("Helper Bot".to_string()),
        message_content: "use <name> here".to_string(),
        message_id: "m1".to_string(),
        has_attachments: false,
        common: CommonChannelMetadata {
            channel_type: ChannelType::Team,
            channel_name: "AI Team".to_string(),
        },
        sender_profile_picture_url: None,
    };
    let row = UserNotificationRow {
        owner_id: macro_user_id::user_id::MacroUserIdStr::try_from_email("owner@example.com")
            .unwrap(),
        notification_id: uuid::Uuid::nil(),
        notification_event_type: ChannelMessageSendMetadata::TYPE_NAME.to_string(),
        entity: EntityType::Channel.with_entity_str("11111111-1111-1111-1111-111111111111"),
        sent: false,
        state: NotificationState::Unseen,
        created_at: Utc::now(),
        viewed_at: None,
        updated_at: Utc::now(),
        deleted_at: None,
        notification_metadata: serde_json::from_value::<TaggedContent<serde_json::Value>>(
            serde_json::to_value(TaggedContent::new(event)).unwrap(),
        )
        .unwrap(),
        sender_id: None,
    };
    let digest = EmailDigestNotification::new_from_digest_batch(
        DigestBatch {
            user_id: row.owner_id.clone(),
            notifications: vec![row],
        },
        Environment::Production,
        Hmac::<Sha256>::new_from_slice(b"test-secret").unwrap(),
    )
    .unwrap();

    let html = digest.inner_html_string;
    assert!(html.contains("use &#60;name&#62; here"), "{html}");
    assert!(!html.contains("more notification"), "{html}");
}
