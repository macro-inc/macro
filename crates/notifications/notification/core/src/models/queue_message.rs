//! Queue message models for notification delivery via SQS.

use crate::models::{
    Notification, NotificationExtEmail, NotificationTypeName, RateLimitConfig, RateLimitKey,
    TaggedContent,
    apple::APNSPushNotification,
    email_notification_digest::{BatchSend, PushNotificationsEnabled, StateMachineDecisionA},
    mobile::MessageAttributes,
    request::SendNotificationRequest,
};
use chrono::{DateTime, Utc};
use cowlike::CowLike;
use entity_kind::Entity;
use macro_user_id::email::EmailStr;
use macro_user_id::user_id::MacroUserIdStr;
use rate_limit_core::RateLimitExceeded;
use rootcause::Report;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Per-user push delivery targets. Legacy names preserve queued iOS messages.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserApnsEndpoints {
    /// The iOS device endpoint ARNs for this user.
    pub endpoints: Vec<String>,
    /// Android endpoints share the user's delivery/fallback decision with iOS.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub android_endpoints: Vec<String>,
    /// State machine data if the ingress decision was indeterminate for this user.
    #[serde(default)]
    pub digest_state: Option<Box<BatchSend<PushNotificationsEnabled>>>,
}

/// Mobile push targets using the existing APNS content template and queue format.
#[derive(Debug, Serialize, Deserialize)]
pub struct APNSTargets<T> {
    /// The APNS notification payload.
    pub notif: APNSPushNotification<T>,
    /// The APNS message attributes.
    pub attributes: MessageAttributes,
    /// Per-user iOS/Android endpoints and one shared fallback decision.
    pub ios_device_endpoints: HashMap<MacroUserIdStr<'static>, UserApnsEndpoints>,
}

/// Email notification payload.
///
/// The optional fields are queued as JSON, so each carries `#[serde(default)]` for messages
/// queued before it existed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EmailContent {
    /// The email subject line.
    pub subject: String,
    /// The HTML email body. Unsubscribe placeholders are signed in this part only.
    pub body: String,
    /// A plain-text alternative to `body`.
    #[serde(default)]
    pub text: Option<String>,
    /// The person the email is sent on behalf of. The sender shows it as the From display
    /// name, marked as sent via Macro, while the address stays Macro's.
    #[serde(default)]
    pub from_name: Option<String>,
    /// The address replies go to instead of Macro's no-reply sender.
    #[serde(default)]
    pub reply_to: Option<EmailStr<'static>>,
}

impl EmailContent {
    /// An HTML-only email from Macro itself.
    pub fn new(subject: String, body: String) -> Self {
        Self {
            subject,
            body,
            text: None,
            from_name: None,
            reply_to: None,
        }
    }
}

/// Email notification payload.
#[derive(Debug, Serialize, Deserialize)]
pub struct EmailNotification<'a> {
    /// The recipient email/user ID.
    pub(crate) to: MacroUserIdStr<'a>,
    /// The email content (subject and body).
    pub content: EmailContent,

    pub(crate) rate_limit_config: RateLimitConfig,

    pub(crate) rate_limit_key: RateLimitKey,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct EmailCreateBundle {
    /// A connected address verified by the producing domain, for a single recipient.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    destination: Option<MacroUserIdStr<'static>>,
    /// The email content (subject and body).
    content: EmailContent,

    /// the configuration for the rate limit of the email
    rate_limit_config: RateLimitConfig,

    /// the key for this particular rate limit bucket
    rate_limit_key: RateLimitKey,
}

impl EmailCreateBundle {
    pub(crate) fn new<T: NotificationExtEmail>(notif: &T) -> Self {
        let rate_limit_config = T::rate_limit_config();
        let rate_limit_key = notif.rate_limit_key();
        let content = notif.format_email();
        EmailCreateBundle {
            destination: None,
            content,
            rate_limit_config,
            rate_limit_key,
        }
    }

    pub(crate) fn with_destination(mut self, destination: MacroUserIdStr<'static>) -> Self {
        self.destination = Some(destination);
        self
    }

    pub(crate) fn with_recipient<'a>(self, to: MacroUserIdStr<'a>) -> EmailNotification<'a> {
        let EmailCreateBundle {
            destination,
            content,
            rate_limit_config,
            rate_limit_key,
        } = self;
        EmailNotification {
            to: destination.unwrap_or(to),
            content,
            rate_limit_config,
            rate_limit_key,
        }
    }
}

impl<'a> EmailNotification<'a> {
    /// return the value of the recipient of the email
    pub fn to(&'a self) -> MacroUserIdStr<'a> {
        self.to.copied()
    }
}

/// the value of the inner payload inside [ConnGatewayNotification]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct RealtimeNotif<T> {
    /// The notification ID.
    pub notification_id: uuid::Uuid,
    /// The notification event type string (e.g. "channel_mention").
    /// TODO make this a new type
    pub notification_event_type: String,
    /// The entity the notification is about.
    #[serde(flatten)]
    pub entity: Entity<'static>,
    /// Whether the notification has been sent.
    pub sent: bool,
    /// The authoritative lifecycle state, independent of viewing timestamps.
    pub state: super::NotificationState,
    /// When the notification was created.
    pub created_at: DateTime<Utc>,
    /// When the notification was viewed/seen.
    pub viewed_at: Option<DateTime<Utc>>,
    /// When the notification was last updated.
    pub updated_at: DateTime<Utc>,
    /// When the notification was deleted.
    pub deleted_at: Option<DateTime<Utc>>,
    /// Deserialized notification metadata.
    pub notification_metadata: T,
    /// The user who triggered the notification.
    pub sender_id: Option<MacroUserIdStr<'static>>,
}

/// Concrete schema type for [`RealtimeNotif`] with `serde_json::Value` metadata.
///
/// Used for OpenAPI schema generation — serializes identically to
/// `RealtimeNotif<serde_json::Value>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct ConnGatewayNotificationPayload(pub RealtimeNotif<TaggedContent<serde_json::Value>>);

/// Connection gateway (WebSocket) notification payload.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub(crate) struct ConnGatewayNotification<'a, T> {
    /// The notification payload to send.
    pub(crate) notif: RealtimeNotif<TaggedContent<T>>,
    /// The recipients to deliver to.
    pub(crate) recipients: Vec<MacroUserIdStr<'a>>,
}

impl<'a, T: Clone> ConnGatewayNotification<'a, T> {
    pub(crate) fn clone_from_request<U>(id: Uuid, req: &SendNotificationRequest<'a, T, U>) -> Self {
        ConnGatewayNotification {
            notif: RealtimeNotif {
                notification_id: id,
                notification_event_type: req.req.notification.tag.as_ref().to_string(),
                entity: req.req.notification_entity.clone().into_owned(),
                sent: true,
                state: super::NotificationState::Unseen,
                created_at: Utc::now(),
                viewed_at: None,
                updated_at: Utc::now(),
                deleted_at: None,
                notification_metadata: req.req.notification.clone(),
                sender_id: req.req.sender_id.as_ref().map(|x| x.clone().into_owned()),
            },
            recipients: req.req.recipient_ids.iter().cloned().collect(),
        }
    }
}

#[cfg(test)]
impl<'a, T: Notification> ConnGatewayNotification<'a, T> {
    /// function which is used for testing do not use in runtime code
    pub fn testing_to_value(self) -> ConnGatewayNotification<'a, serde_json::Value> {
        let ConnGatewayNotification {
            notif:
                RealtimeNotif {
                    notification_id,
                    notification_event_type,
                    entity,
                    sent,
                    state,
                    created_at,
                    viewed_at,
                    updated_at,
                    deleted_at,
                    notification_metadata: TaggedContent { tag, content },
                    sender_id,
                },
            recipients,
        } = self;

        ConnGatewayNotification {
            notif: RealtimeNotif {
                notification_id,
                notification_event_type,
                entity,
                sent,
                state,
                created_at,
                viewed_at,
                updated_at,
                deleted_at,
                notification_metadata: TaggedContent {
                    tag,
                    content: serde_json::to_value(content).unwrap(),
                },
                sender_id,
            },
            recipients,
        }
    }
}

/// The delivery channel variants.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) enum NotificationChannel<'a, T, U> {
    /// Mobile push delivery; the legacy variant name preserves queued messages.
    Ios(Box<APNSTargets<U>>),
    /// Delivering to a user's email inbox.
    Email(EmailNotification<'a>),
    /// Delivering a foreground notification via connection gateway.
    ConnGateway(ConnGatewayNotification<'a, T>),
}

impl<'a, T, U> NotificationChannel<'a, T, U> {
    fn with_timestamps(self, created_at: DateTime<Utc>, updated_at: DateTime<Utc>) -> Self {
        match self {
            NotificationChannel::Ios(apnstargets) => NotificationChannel::Ios(apnstargets),
            NotificationChannel::Email(email_notification) => {
                NotificationChannel::Email(email_notification)
            }
            NotificationChannel::ConnGateway(ConnGatewayNotification {
                notif:
                    RealtimeNotif {
                        notification_id,
                        notification_event_type,
                        entity,
                        sent,
                        state,
                        created_at: _,
                        viewed_at,
                        updated_at: _,
                        deleted_at,
                        notification_metadata,
                        sender_id,
                    },
                recipients,
            }) => NotificationChannel::ConnGateway(ConnGatewayNotification {
                notif: RealtimeNotif {
                    notification_id,
                    notification_event_type,
                    entity,
                    sent,
                    state,
                    created_at,
                    viewed_at,
                    updated_at,
                    deleted_at,
                    notification_metadata,
                    sender_id,
                },
                recipients,
            }),
        }
    }
}

/// Message published to SQS after DB persistence.
/// Contains everything needed for delivery.
///
/// Construct with the helper for the delivery channel.
#[derive(Debug, Serialize, Deserialize)]
pub struct QueueMessage<'a, T, U> {
    message_type: String,
    content: NotificationChannel<'a, T, U>,
    /// W3C trace context from ingress. Older messages omit it.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    trace_context: HashMap<String, String>,
}

impl<'a, T, U> QueueMessage<'a, T, U> {
    /// Create a new queue message. Only valid notification types can be published.
    pub(crate) fn new_from_conn_gateway(content: ConnGatewayNotification<'a, T>) -> Self {
        Self {
            message_type: content.notif.notification_metadata.tag.as_ref().to_string(),
            content: NotificationChannel::ConnGateway(content),
            trace_context: HashMap::new(),
        }
    }

    pub(crate) fn new_from_email(
        content: EmailNotification<'a>,
        typename: &NotificationTypeName,
    ) -> Self {
        Self {
            message_type: typename.as_ref().to_string(),
            content: NotificationChannel::Email(content),
            trace_context: HashMap::new(),
        }
    }

    pub(crate) fn new_from_apns(content: APNSTargets<U>, typename: &NotificationTypeName) -> Self {
        Self {
            message_type: typename.as_ref().to_string(),
            content: NotificationChannel::Ios(Box::new(content)),
            trace_context: HashMap::new(),
        }
    }

    pub(crate) fn with_timestamps(
        self,
        created_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
    ) -> Self {
        Self {
            content: self.content.with_timestamps(created_at, updated_at),
            ..self
        }
    }

    /// Carry the publishing span across the team-join delivery boundary.
    pub(crate) fn with_delivery_trace_context(mut self) -> Self {
        if self.message_type() == super::TEAM_MEMBER_JOINED_EVENT_TYPE {
            self.trace_context = crate::trace_context::current();
        }
        self
    }

    /// Link the current delivery span to the ingress span carried by this message.
    pub(crate) fn link_delivery_trace(&self) {
        if self.message_type() == super::TEAM_MEMBER_JOINED_EVENT_TYPE {
            crate::trace_context::link(&tracing::Span::current(), &self.trace_context);
        }
    }
}

impl<'a, T, U> QueueMessage<'a, T, U> {
    /// The notification type this message delivers.
    pub(crate) fn message_type(&self) -> &str {
        &self.message_type
    }

    /// Consume the message and return its content.
    pub(crate) fn into_inner(self) -> NotificationChannel<'a, T, U> {
        self.content
    }
}

#[cfg(test)]
impl<'a, T, U> QueueMessage<'a, T, U> {
    /// Test-only constructor that doesn't require `T: Notification`.
    pub(crate) fn new_test(message_type: String, content: NotificationChannel<'a, T, U>) -> Self {
        Self {
            message_type,
            content,
            trace_context: HashMap::new(),
        }
    }
}

/// a wrapper type over [QueueMessage] which can only be opened by providing the decision from the bulk digest state machine
pub(crate) struct QueueMessageNeedsStateMachine<'a, T, U>(Vec<QueueMessage<'a, T, U>>);

impl<'a, T, U> QueueMessageNeedsStateMachine<'a, T, U> {
    pub fn new(messages: Vec<QueueMessage<'a, T, U>>) -> Self {
        Self(messages)
    }

    /// open the inner container by applying the state machine output to the necessary fields
    pub fn with_state_decisions(
        self,
        states: Vec<Result<StateMachineDecisionA, Report>>,
    ) -> impl Iterator<Item = QueueMessage<'a, T, U>> {
        // Collect indeterminate decisions keyed by owner_id
        let indeterminates: HashMap<
            MacroUserIdStr<'static>,
            Box<BatchSend<PushNotificationsEnabled>>,
        > = states
            .into_iter()
            .filter_map(|v| match v {
                Ok(StateMachineDecisionA::Indeterminate(indeterminate)) => Some(indeterminate),
                Err(_)
                | Ok(StateMachineDecisionA::DontSend(_))
                | Ok(StateMachineDecisionA::BatchWasQueued(_)) => None,
            })
            .map(|batch| {
                let owner = batch.inner().owner_id().clone();
                (owner, batch)
            })
            .collect();

        let mut indeterminates = Some(indeterminates);

        let map_msg = move |mut msg: QueueMessage<'a, T, U>| {
            if let NotificationChannel::Ios(ios) = &mut msg.content {
                if let Some(ref mut lookup) = indeterminates {
                    for (user_id, user_endpoints) in &mut ios.ios_device_endpoints {
                        if let Some(entry) = lookup.remove(user_id) {
                            user_endpoints.digest_state = Some(entry);
                        }
                    }
                }
                indeterminates = None;
            }

            msg
        };

        self.0.into_iter().map(map_msg)
    }
}

/// Custom data payload for a silent background push that clears a previously
/// delivered notification from the user's device.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClearPushIdentifier {
    /// The collapse key identifier used to match the notification to clear.
    pub identifier: String,
}

impl Notification for ClearPushIdentifier {
    const TYPE_NAME: &'static str = "clear_push_notification";
}

/// Raw message received from SQS.
#[derive(Debug)]
pub struct RawQueueMessage {
    /// The deserialized queue message body.
    pub body: QueueMessage<'static, serde_json::Value, serde_json::Value>,
    /// The receipt handle for deleting the message after processing.
    pub receipt_handle: String,
}

/// Successful delivery result.
#[derive(Debug)]
pub enum DeliverySuccess {
    /// Delivered via iOS push.
    Ios,
    /// Delivered via Android push.
    Android,
    /// Delivered via connection gateway (WebSocket).
    ConnGateway,
    /// Delivered via email.
    Email,
}

/// Failure during notification delivery.
#[derive(Debug, Error)]
pub enum DeliveryFailure {
    /// The rate limit for this notification type was exceeded.
    #[error("The rate limit was exceeded")]
    RateLimit(RateLimitExceeded),
    /// a timeout limit was reached trying to deliver the notif
    #[error("A timeout was reached")]
    Timeout,
    /// A mobile push delivery error occurred with APNS or FCM.
    #[error("A mobile push delivery error occurred")]
    Mobile,
    /// A delivery error occurred.
    #[error("A delivery error occured")]
    Other,
}

/// Message published to the ingress SQS queue.
///
/// Wraps a type-erased [`SendNotificationRequest`] so callers can push
/// notification requests to a queue without needing database or state-machine
/// dependencies. A worker in `notification_service` picks up these messages
/// and processes them through [`crate::service::NotificationIngressService`].
#[derive(Serialize, Deserialize)]
pub struct IngressQueueMessage {
    /// The type-erased notification request.
    pub request: SendNotificationRequest<'static, serde_json::Value, serde_json::Value>,
    /// W3C trace context of the request that sent it; empty in messages from
    /// senders that predate it.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub trace_context: HashMap<String, String>,
}

impl IngressQueueMessage {
    /// Type-erase a typed request via serde round-trip.
    pub fn from_request<T: Serialize, U: Serialize>(
        req: &SendNotificationRequest<'_, T, U>,
    ) -> Result<Self, serde_json::Error> {
        let value = serde_json::to_value(req)?;
        let request = serde_json::from_value(value)?;
        Ok(Self {
            request,
            trace_context: crate::trace_context::current(),
        })
    }

    /// The notification id this message writes.
    pub fn notification_id(&self) -> Uuid {
        self.request.uuid_to_write
    }

    /// The notification type this message sends, e.g. `ping`.
    pub fn event_type(&self) -> &str {
        self.request.req.notification.tag.as_ref()
    }
}

/// Raw message received from the ingress SQS queue.
pub struct RawIngressQueueMessage {
    /// The deserialized ingress queue message body.
    pub body: IngressQueueMessage,
    /// The receipt handle for deleting the message after processing.
    pub receipt_handle: String,
}
