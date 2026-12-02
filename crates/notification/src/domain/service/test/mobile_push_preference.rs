use super::*;
use crate::domain::models::MobilePushPreference;
use crate::domain::models::queue_message::IngressQueueMessage;

const WHATSAPP_MOBILE: &str = "whatsapp-mobile-notification";

/// A WhatsApp chat message, as `model_notifications` declares it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct WhatsAppMessage {
    chat_name: String,
}

impl Notification for WhatsAppMessage {
    const TYPE_NAME: &'static str = "external_chat_message";
}

impl NotificationExtIos for WhatsAppMessage {
    type NotifData = WhatsAppMessage;

    fn collapse_key(&self, _entity: &Entity<'_>) -> NotifCollapseKey {
        NotifCollapseKey::new("external_chat")
    }

    fn as_apns<'a>(
        &self,
        _sender: Option<MacroUserIdStr<'a>>,
        _entity: &Entity<'_>,
        _notification_id: Uuid,
    ) -> Option<APNSPushNotification<Self::NotifData>> {
        Some(APNSPushNotification {
            aps: Default::default(),
            push_notification_data: self.clone(),
        })
    }

    fn mobile_push_preference(&self) -> Option<MobilePushPreference> {
        Some(MobilePushPreference::WhatsappMobileNotification)
    }
}

fn repository_with_phones(users: &[&MacroUserIdStr<'static>]) -> MockRepository {
    users.iter().fold(MockRepository::new(), |repo, user| {
        repo.with_device_endpoint(
            (*user).clone(),
            DeviceEndpoint::Ios(format!("ios-{}", user.as_ref())),
        )
        .with_device_endpoint(
            (*user).clone(),
            DeviceEndpoint::Android(format!("android-{}", user.as_ref())),
        )
    })
}

/// Sends the WhatsApp message through the ingress queue, as production does,
/// and returns the published queue messages and the recipients notified.
async fn send_whatsapp_message(
    repo: MockRepository,
    recipients: &[&MacroUserIdStr<'static>],
) -> (Vec<serde_json::Value>, HashSet<String>) {
    let queue = Arc::new(MockQueue::new());
    let service = NotificationIngressService::new(repo, queue.clone(), MockStateMachine);
    let request = SendNotificationRequestBuilder {
        notification_entity: EntityType::ExternalChat.with_entity_str("chat"),
        secondary_notification_entity: None,
        notification: WhatsAppMessage {
            chat_name: "Family".into(),
        },
        sender_id: None,
        recipient_ids: recipients.iter().map(|user| (*user).clone()).collect(),
    }
    .into_request()
    .with_apns()
    .with_conn_gateway();
    let queued = IngressQueueMessage::from_request(&request).unwrap();
    let result = service
        .process_from_queue(queued.request)
        .await
        .unwrap()
        .unwrap();
    let notified = result
        .notified_recipients
        .iter()
        .map(|user| user.as_ref().to_string())
        .collect();
    (queue.get_published(), notified)
}

fn desktop_recipients(published: &[serde_json::Value]) -> HashSet<String> {
    let desktop = published
        .iter()
        .find(|message| message["content"]["ConnGateway"].is_object())
        .expect("desktop delivery is queued");
    serde_json::from_value(desktop["content"]["ConnGateway"]["recipients"].clone()).unwrap()
}

fn mobile_recipients(published: &[serde_json::Value]) -> HashSet<String> {
    published
        .iter()
        .find(|message| message["content"]["Ios"].is_object())
        .map(|mobile| {
            mobile["content"]["Ios"]["ios_device_endpoints"]
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn whatsapp_messages_reach_phones_by_default() {
    let alice = test_user_id("alice@example.com");
    let (published, notified) =
        send_whatsapp_message(repository_with_phones(&[&alice]), &[&alice]).await;

    let everyone = HashSet::from([alice.as_ref().to_string()]);
    assert_eq!(notified, everyone);
    assert_eq!(desktop_recipients(&published), everyone);
    assert_eq!(mobile_recipients(&published), everyone);
    let mobile = published
        .iter()
        .find(|message| message["content"]["Ios"].is_object())
        .unwrap();
    let phones = &mobile["content"]["Ios"]["ios_device_endpoints"][alice.as_ref()];
    assert_eq!(
        phones["endpoints"],
        json!([format!("ios-{}", alice.as_ref())])
    );
    assert_eq!(
        phones["android_endpoints"],
        json!([format!("android-{}", alice.as_ref())])
    );
}

#[tokio::test]
async fn whatsapp_on_mobile_off_drops_only_that_users_phone_push() {
    let alice = test_user_id("alice@example.com");
    let bob = test_user_id("bob@example.com");
    let repo =
        repository_with_phones(&[&alice, &bob]).with_disabled_type(WHATSAPP_MOBILE, alice.clone());
    let (published, notified) = send_whatsapp_message(repo, &[&alice, &bob]).await;

    let everyone = HashSet::from([alice.as_ref().to_string(), bob.as_ref().to_string()]);
    // The inbox item and desktop delivery still reach Alice.
    assert_eq!(notified, everyone);
    assert_eq!(desktop_recipients(&published), everyone);
    // Neither her iPhone nor her Android phone is alerted; Bob's still are.
    assert_eq!(
        mobile_recipients(&published),
        HashSet::from([bob.as_ref().to_string()])
    );
}

#[tokio::test]
async fn whatsapp_on_mobile_off_queues_no_push_when_nobody_wants_one() {
    let alice = test_user_id("alice@example.com");
    let repo = repository_with_phones(&[&alice]).with_disabled_type(WHATSAPP_MOBILE, alice.clone());
    let (published, notified) = send_whatsapp_message(repo, &[&alice]).await;

    let everyone = HashSet::from([alice.as_ref().to_string()]);
    assert_eq!(notified, everyone);
    assert_eq!(desktop_recipients(&published), everyone);
    assert!(
        published
            .iter()
            .all(|message| !message["content"]["Ios"].is_object())
    );
}

#[tokio::test]
async fn whatsapp_on_mobile_off_keeps_other_mobile_pushes() {
    let alice = test_user_id("alice@example.com");
    let queue = Arc::new(MockQueue::new());
    let service = NotificationIngressService::new(
        repository_with_phones(&[&alice]).with_disabled_type(WHATSAPP_MOBILE, alice.clone()),
        queue.clone(),
        MockStateMachine,
    );
    service
        .send_notification(
            SendNotificationRequestBuilder {
                notification_entity: EntityType::Channel.with_entity_str("channel"),
                secondary_notification_entity: None,
                notification: TestNotification {
                    message: "Hello".into(),
                },
                sender_id: None,
                recipient_ids: HashSet::from([alice.clone()]),
            }
            .into_request()
            .with_apns()
            .with_conn_gateway(),
        )
        .await
        .unwrap();

    assert_eq!(
        mobile_recipients(&queue.get_published()),
        HashSet::from([alice.as_ref().to_string()])
    );
}
