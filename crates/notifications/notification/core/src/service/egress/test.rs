use super::*;
use crate::models::apple::{AlertDictionary, Aps};
use serde_json::json;

#[test]
fn ios_delivery_binds_the_destination_to_each_receiving_account() {
    let template = APNSPushNotification {
        aps: Aps::default(),
        push_notification_data: json!({
            "notificationId": "019a0000-0000-7000-8000-000000000004",
            "recipientId": "macro|stale@example.com",
            "navigation": {
                "type": "channel",
                "channelId": "019a0000-0000-7000-8000-000000000001",
                "messageId": "019a0000-0000-7000-8000-000000000002",
                "threadId": null
            }
        }),
    };
    for email in ["alice@example.com", "bob@example.com"] {
        let recipient = MacroUserIdStr::try_from_email(email).unwrap();
        let payload = serde_json::to_value(ios_notification(&template, &recipient)).unwrap();
        assert_eq!(payload["recipientId"], recipient.as_ref());
        assert_eq!(
            payload["navigation"],
            template.push_notification_data["navigation"]
        );
        assert_eq!(
            payload["notificationId"],
            template.push_notification_data["notificationId"]
        );
    }
    assert_eq!(
        template.push_notification_data["recipientId"],
        "macro|stale@example.com"
    );
}

fn notification(alert: Option<Alert>, push_type: PushType) -> FCMMessage<serde_json::Value> {
    android_notification(
        &APNSTargets {
            notif: APNSPushNotification {
                aps: Aps {
                    alert,
                    ..Default::default()
                },
                push_notification_data: json!({"notificationId": "notification-id"}),
            },
            attributes: MessageAttributes {
                push_type,
                collapse_key: "identifier".into(),
            },
            ios_device_endpoints: Default::default(),
        },
        MacroUserIdStr::parse_from_str("macro|alice@example.com")
            .unwrap()
            .into_owned(),
    )
}

#[test]
fn empty_alerts_have_visible_fallback_text() {
    for alert in [
        None,
        Some(Alert::Simple(String::new())),
        Some(Alert::Simple(" \n".into())),
        Some(Alert::Dictionary(AlertDictionary::default())),
        Some(Alert::Dictionary(AlertDictionary {
            title: Some(" ".into()),
            subtitle: Some("\t".into()),
            body: Some("\n".into()),
            ..Default::default()
        })),
    ] {
        let message = notification(alert, PushType::Alert);
        assert_eq!(message.title.as_deref(), Some("New notification"));
        assert_eq!(message.identifier, "identifier");
        assert_eq!(message.data["notificationId"], "notification-id");
        assert_eq!(message.recipient_id.as_ref(), "macro|alice@example.com");
    }
}

#[test]
fn visible_alert_content_is_preserved() {
    let simple = notification(Some(Alert::Simple("Hello".into())), PushType::Alert);
    assert_eq!(simple.title.as_deref(), Some(""));
    assert_eq!(simple.body.as_deref(), Some("Hello"));
    let structured = notification(
        Some(Alert::Dictionary(AlertDictionary {
            title: Some("Alice".into()),
            subtitle: Some("Project".into()),
            body: Some("Hello".into()),
            ..Default::default()
        })),
        PushType::Alert,
    );
    assert_eq!(structured.title.as_deref(), Some("Alice — Project"));
    assert_eq!(structured.body.as_deref(), Some("Hello"));
}

#[test]
fn silent_clear_does_not_get_fallback_text() {
    let message = notification(None, PushType::Background);
    assert!(message.title.is_none());
    assert!(message.body.is_none());
    assert_eq!(message.identifier, "identifier");
}

fn long_message() -> String {
    // Multi-byte characters and JSON-escaped characters around every cut.
    "Long channel message 🚀 with \"quotes\" and é\n".repeat(250)
}

fn channel_push(alert: Alert) -> APNSPushNotification<serde_json::Value> {
    APNSPushNotification {
        aps: Aps {
            alert: Some(alert),
            ..Default::default()
        },
        push_notification_data: json!({
            "notificationId": "019a0000-0000-7000-8000-000000000004",
            "navigation": {
                "type": "channel",
                "channelId": "019a0000-0000-7000-8000-000000000001",
                "messageId": "019a0000-0000-7000-8000-000000000002",
                "threadId": null
            }
        }),
    }
}

#[test]
fn long_ios_alert_body_is_shortened_to_fit_apns_limit() {
    let body = long_message();
    assert!(body.len() > 10_000);
    let recipient = MacroUserIdStr::try_from_email("alice@example.com").unwrap();
    for alert in [
        Alert::Dictionary(AlertDictionary {
            title: Some("#general".into()),
            subtitle: Some("Alice".into()),
            body: Some(body.clone()),
            ..Default::default()
        }),
        Alert::Simple(body.clone()),
    ] {
        let template = channel_push(alert);
        let notification = ios_notification(&template, &recipient);
        let size = serde_json::to_vec(&notification).unwrap().len();
        assert!(size <= PUSH_MAX_BYTES, "payload is {size} bytes");
        assert!(size > PUSH_MAX_BYTES - 100, "cut too much: {size} bytes");

        let shortened = match notification.aps.alert.as_ref().unwrap() {
            Alert::Simple(body) => body.clone(),
            Alert::Dictionary(alert) => {
                assert_eq!(alert.title.as_deref(), Some("#general"));
                assert_eq!(alert.subtitle.as_deref(), Some("Alice"));
                alert.body.clone().unwrap()
            }
        };
        let kept = shortened.strip_suffix('…').expect("ends with an ellipsis");
        assert!(body.starts_with(kept));

        let data = &notification.push_notification_data;
        assert_eq!(data["recipientId"], recipient.as_ref());
        assert_eq!(
            data["notificationId"],
            template.push_notification_data["notificationId"]
        );
        assert_eq!(
            data["navigation"],
            template.push_notification_data["navigation"]
        );
    }
}

#[test]
fn short_ios_alert_is_untouched() {
    let recipient = MacroUserIdStr::try_from_email("alice@example.com").unwrap();
    let template = channel_push(Alert::Dictionary(AlertDictionary {
        title: Some("#general".into()),
        body: Some("hello 🚀".into()),
        ..Default::default()
    }));
    let notification = ios_notification(&template, &recipient);
    let Some(Alert::Dictionary(alert)) = notification.aps.alert else {
        panic!("dictionary alert");
    };
    assert_eq!(alert.body.as_deref(), Some("hello 🚀"));
}

#[test]
fn oversized_ios_title_is_shortened_after_the_body() {
    let recipient = MacroUserIdStr::try_from_email("alice@example.com").unwrap();
    let template = channel_push(Alert::Dictionary(AlertDictionary {
        title: Some(long_message()),
        body: Some(long_message()),
        ..Default::default()
    }));
    let notification = ios_notification(&template, &recipient);
    assert!(serde_json::to_vec(&notification).unwrap().len() <= PUSH_MAX_BYTES);
    let Some(Alert::Dictionary(alert)) = notification.aps.alert else {
        panic!("dictionary alert");
    };
    assert_eq!(alert.body.as_deref(), Some(""));
    assert!(alert.title.unwrap().ends_with('…'));
}

#[test]
fn long_android_body_is_shortened_to_fit_fcm_limit() {
    let body = long_message();
    let message = notification(
        Some(Alert::Dictionary(AlertDictionary {
            title: Some("#general".into()),
            body: Some(body.clone()),
            ..Default::default()
        })),
        PushType::Alert,
    );
    assert!(serde_json::to_vec(&message).unwrap().len() <= PUSH_MAX_BYTES);
    assert_eq!(message.title.as_deref(), Some("#general"));
    let shortened = message.body.unwrap();
    assert!(body.starts_with(shortened.strip_suffix('…').unwrap()));
    assert_eq!(message.data["notificationId"], "notification-id");
}
