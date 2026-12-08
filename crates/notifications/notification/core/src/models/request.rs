//! Request and response models for the notification service.

use crate::channel_settings::ChannelNotificationKind;
use crate::models::{
    ExclusionReason, FilteredRecipient, MobilePushPreference, MobilePushRecipients, Notification,
    NotificationExtEmail, NotificationExtIos, RecipientExclusion, TaggedContent,
    apple::APNSPushNotification,
    mobile::{self, MessageAttributes},
    queue_message::EmailCreateBundle,
};
use cowlike::CowLike;
use entity_kind::Entity;
use itertools::Itertools;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use uuid::Uuid;

/// User-facing notification categories used for list filtering.
#[allow(missing_docs)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ai_tool", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum NotificationCategory {
    Email,
    Message,
    Channel,
    Document,
    Project,
    Chat,
    Call,
    Task,
    Github,
    Reminder,
    Calendar,
    Agent,
}

/// Request to send a notification.
///
/// Generic over the notification payload type `T`, which must implement
/// the `Notification` trait. The event type is derived from `T::TYPE_NAME`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendNotificationRequestBuilder<'a, T> {
    /// The entity associated with this notification (e.g., Channel, Team, Document).
    pub notification_entity: Entity<'a>,
    /// The secondary entity associated with this notification (e.g., Channel, Team, Document).
    pub secondary_notification_entity: Option<Entity<'a>>,
    /// The notification payload (implements `Notification` trait).
    pub notification: T,
    /// The user who triggered this notification (optional).
    pub sender_id: Option<MacroUserIdStr<'a>>,
    /// The users who should receive this notification.
    pub recipient_ids: HashSet<MacroUserIdStr<'a>>,
}

impl<'a, T> SendNotificationRequestBuilder<'a, T>
where
    T: Notification,
{
    /// Convert this builder into a full request with optional delivery customizers.
    pub fn into_request(self) -> SendNotificationRequest<'a, T, ()> {
        self.into_request_with_id(Uuid::now_v7())
    }

    /// As [`Self::into_request`], with the notification id chosen by the
    /// caller. Creating a notification is idempotent on its id, so a producer
    /// that derives the id from its own event can be redelivered that event
    /// without notifying twice.
    pub fn into_request_with_id(self, notification_id: Uuid) -> SendNotificationRequest<'a, T, ()> {
        let SendNotificationRequestBuilder {
            notification_entity,
            secondary_notification_entity,
            notification,
            sender_id,
            recipient_ids,
        } = self;
        SendNotificationRequest {
            uuid_to_write: notification_id,
            req: SendNotificationRequestBuilder {
                notification_entity,
                secondary_notification_entity,
                notification: TaggedContent::new(notification),
                sender_id,
                recipient_ids,
            },
            build_apns: None,
            build_email: None,
            send_conn_gateway: false,
            mobile_push_exclusions: MobilePushRecipients::default(),
            mention_fallback_recipient_ids: HashSet::new(),
            channel_settings_kind: None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct BuildApnsOutput<U> {
    pub(crate) notif: APNSPushNotification<U>,
    pub(crate) attr: MessageAttributes,
    /// Recipients who disabled this setting get no mobile push.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) preference: Option<MobilePushPreference>,
}

/// Full notification request with optional delivery channel builders.
///
/// Created from [`SendNotificationRequestBuilder::into_request`] and can be
/// customized with APNS and email builders.
#[derive(Serialize, Deserialize)]
pub struct SendNotificationRequest<'a, T, U> {
    pub(crate) req: SendNotificationRequestBuilder<'a, TaggedContent<T>>,
    /// the uuid that will be written to db as PK
    pub(crate) uuid_to_write: Uuid,
    /// define how to turn t into an APNSPushNotitication T to be sent to ios
    pub(crate) build_apns: Option<BuildApnsOutput<U>>,
    /// define how to turn T into an email content to be sent as an email
    pub(crate) build_email: Option<EmailCreateBundle>,
    /// connection gateway accepts arbitrary json so we just ask if its enabled or not
    pub(crate) send_conn_gateway: bool,
    /// Platforms already handled by another delivery path for these recipients.
    #[serde(default)]
    pub(crate) mobile_push_exclusions: MobilePushRecipients,
    /// Users this message @mentions, who received a mention notification
    /// instead of this one. Ingress adds back each one who turned mentions off
    /// for the channel, so they still hear about the message.
    #[serde(default, skip_serializing_if = "HashSet::is_empty")]
    pub(crate) mention_fallback_recipient_ids: HashSet<MacroUserIdStr<'a>>,
    /// The channel notification setting that decides who receives this
    /// notification, when it is not the one named by its event type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) channel_settings_kind: Option<ChannelNotificationKind>,
}

impl<T, U> SendNotificationRequest<'_, T, U> {
    /// Whether the request is also sent through the connection gateway.
    pub fn send_conn_gateway(&self) -> bool {
        self.send_conn_gateway
    }
}

impl<'a, T: NotificationExtIos, U> SendNotificationRequest<'a, T, U> {
    /// Add a custom APNS notification builder.
    pub fn with_apns(self) -> SendNotificationRequest<'a, T, T::NotifData> {
        let SendNotificationRequest {
            req,
            build_apns: _,
            build_email,
            uuid_to_write,
            send_conn_gateway,
            mobile_push_exclusions,
            mention_fallback_recipient_ids,
            channel_settings_kind,
        } = self;

        let sender = req.sender_id.clone().map(CowLike::into_owned);
        let entity = req.notification_entity.clone().into_owned();

        let collapse_key = req
            .notification
            .content
            .collapse_key(&entity)
            .into_hashed()
            .into_inner();
        let attrs = MessageAttributes {
            push_type: mobile::PushType::Alert,
            collapse_key,
        };
        let preference = req.notification.content.mobile_push_preference();
        let build_apns = req
            .notification
            .content
            .as_apns(sender.clone(), &entity, uuid_to_write)
            .map(|apns| BuildApnsOutput {
                notif: apns,
                attr: attrs,
                preference,
            });

        SendNotificationRequest {
            req,
            uuid_to_write,
            build_apns,
            build_email,
            send_conn_gateway,
            mobile_push_exclusions,
            mention_fallback_recipient_ids,
            channel_settings_kind,
        }
    }
}

impl<'a, T: NotificationExtEmail, U> SendNotificationRequest<'a, T, U> {
    /// Deliver one user's notification to a connected address verified by the
    /// producing domain. Recipient preference/access filtering still uses the
    /// actual Macro user. Multi-recipient redirection is deliberately rejected.
    pub fn with_email_destination(
        mut self,
        owner: &MacroUserIdStr<'_>,
        destination: MacroUserIdStr<'static>,
    ) -> Result<Self, rootcause::Report> {
        if self.req.recipient_ids.len() != 1 || !self.req.recipient_ids.contains(owner) {
            return Err(rootcause::report!(
                "An email destination requires one matching notification recipient"
            ));
        }
        self.build_email = Some(
            EmailCreateBundle::new(&self.req.notification.content).with_destination(destination),
        );
        Ok(self)
    }

    /// Add a custom email content builder.
    pub fn with_email(mut self) -> Self {
        self.build_email = Some(EmailCreateBundle::new(&self.req.notification.content));
        self
    }
}

impl<'a, T: Notification, U> SendNotificationRequest<'a, T, U> {
    /// Enable delivery via connection gateway (WebSocket).
    pub fn with_conn_gateway(mut self) -> Self {
        self.send_conn_gateway = true;
        self
    }
}

impl<'a, T, U> SendNotificationRequest<'a, T, U> {
    /// Skip ordinary mobile alerts for recipients already handled on that platform.
    /// Android exclusions apply only to devices registered with native call support;
    /// older APKs always retain ordinary alerts. Other channels and persistence are unchanged.
    pub fn with_mobile_push_exclusions(mut self, recipients: MobilePushRecipients) -> Self {
        self.mobile_push_exclusions = recipients;
        self
    }

    /// Name the users this message @mentions who were left out of this
    /// notification because they get a mention notification. See
    /// [`SendNotificationRequest::mention_fallback_recipient_ids`].
    pub fn with_mention_fallback(mut self, recipients: HashSet<MacroUserIdStr<'a>>) -> Self {
        self.mention_fallback_recipient_ids = recipients;
        self
    }

    /// Let this channel setting, not the one its event type names, decide
    /// who receives the notification.
    pub fn with_channel_settings_kind(mut self, kind: ChannelNotificationKind) -> Self {
        self.channel_settings_kind = Some(kind);
        self
    }

    pub(crate) fn update_recipients(
        mut self,
        muted_users: HashSet<MacroUserIdStr<'a>>,
        unsubscribed_users: HashSet<MacroUserIdStr<'a>>,
        type_disabled_users: HashSet<MacroUserIdStr<'a>>,
        channel_kind_disabled_users: HashSet<MacroUserIdStr<'a>>,
        section_muted_users: HashSet<MacroUserIdStr<'a>>,
        session_kind_disabled_users: HashSet<MacroUserIdStr<'a>>,
    ) -> (Self, Vec<RecipientExclusion<'a>>) {
        let recipient_is_sender = |id: FilteredRecipient<'a>| match (id, &self.req.sender_id) {
            (FilteredRecipient::Allowed(macro_user_id_str), Some(sender))
                if sender == &macro_user_id_str =>
            {
                FilteredRecipient::Excluded(RecipientExclusion {
                    user_id: macro_user_id_str,
                    reason: ExclusionReason::IsSender,
                })
            }
            (x, _) => x,
        };

        let user_muted_notifs = |id: FilteredRecipient<'a>| match id {
            FilteredRecipient::Allowed(macro_user_id_str)
                if muted_users.contains(&macro_user_id_str) =>
            {
                FilteredRecipient::Excluded(RecipientExclusion {
                    user_id: macro_user_id_str,
                    reason: ExclusionReason::MutedNotifications,
                })
            }
            x => x,
        };

        let notif_type_is_ignored = |id: FilteredRecipient<'a>| match id {
            FilteredRecipient::Allowed(macro_user_id_str)
                if unsubscribed_users.contains(&macro_user_id_str) =>
            {
                FilteredRecipient::Excluded(RecipientExclusion {
                    user_id: macro_user_id_str,
                    reason: ExclusionReason::UnsubscribedFromItem,
                })
            }
            x => x,
        };

        let user_disabled_type = |id: FilteredRecipient<'a>| match id {
            FilteredRecipient::Allowed(macro_user_id_str)
                if type_disabled_users.contains(&macro_user_id_str) =>
            {
                FilteredRecipient::Excluded(RecipientExclusion {
                    user_id: macro_user_id_str,
                    reason: ExclusionReason::DisabledNotificationType,
                })
            }
            x => x,
        };

        let user_disabled_channel_kind = |id: FilteredRecipient<'a>| match id {
            FilteredRecipient::Allowed(macro_user_id_str)
                if channel_kind_disabled_users.contains(&macro_user_id_str) =>
            {
                FilteredRecipient::Excluded(RecipientExclusion {
                    user_id: macro_user_id_str,
                    reason: ExclusionReason::DisabledForChannel,
                })
            }
            x => x,
        };

        let muted_by_sections = |id: FilteredRecipient<'a>| match id {
            FilteredRecipient::Allowed(macro_user_id_str)
                if section_muted_users.contains(&macro_user_id_str) =>
            {
                FilteredRecipient::Excluded(RecipientExclusion {
                    user_id: macro_user_id_str,
                    reason: ExclusionReason::MutedBySections,
                })
            }
            x => x,
        };

        let user_disabled_session_kind = |id: FilteredRecipient<'a>| match id {
            FilteredRecipient::Allowed(macro_user_id_str)
                if session_kind_disabled_users.contains(&macro_user_id_str) =>
            {
                FilteredRecipient::Excluded(RecipientExclusion {
                    user_id: macro_user_id_str,
                    reason: ExclusionReason::DisabledForAgentSession,
                })
            }
            x => x,
        };

        let recipients = std::mem::take(&mut self.req.recipient_ids);

        let (allowed, excluded): (HashSet<_>, Vec<_>) = recipients
            .into_iter()
            .map(FilteredRecipient::Allowed)
            .map(recipient_is_sender)
            .map(user_muted_notifs)
            .map(notif_type_is_ignored)
            .map(user_disabled_type)
            .map(user_disabled_channel_kind)
            .map(muted_by_sections)
            .map(user_disabled_session_kind)
            .partition_map(|r| match r {
                FilteredRecipient::Allowed(a) => itertools::Either::Left(a),
                FilteredRecipient::Excluded(b) => itertools::Either::Right(b),
            });

        self.req.recipient_ids = allowed;

        (self, excluded)
    }
}

impl<'a, T: Notification> SendNotificationRequestBuilder<'a, T> {
    /// Get the event type name from the notification.
    pub fn event_type(&self) -> &'static str {
        T::TYPE_NAME
    }
}

/// Result of sending a notification.
#[derive(Debug, Clone)]
pub struct NotificationResult<'a> {
    /// The unique ID of the created notification.
    pub notification_id: Uuid,
    /// The users who were actually notified (after filtering).
    pub notified_recipients: HashSet<MacroUserIdStr<'a>>,
}

/// the status the user is requesting to set on the notification
#[derive(Debug)]
pub enum NotificationStatus {
    /// the notification has been seen
    Seen,
    /// the notification is either done or _not_ done
    Done(bool),
    /// Reopen done notifications as they were before their done: those in
    /// `unseen` return to unseen, the rest to seen.
    Reopen {
        /// The notifications that were unseen when they were marked done.
        unseen: Vec<uuid::Uuid>,
    },
}

impl NotificationStatus {
    /// States needing an entity-scoped update, plus whether to include rows missing a view time.
    /// ID-scoped writes still return every requested owned row to reconcile retries.
    pub fn entity_update_filter(&self) -> (&'static [super::NotificationState], bool) {
        use super::NotificationState;
        match self {
            Self::Seen => (&[NotificationState::Unseen], true),
            Self::Done(true) => (&NotificationState::ACTIVE, false),
            Self::Done(false) | Self::Reopen { .. } => (&[NotificationState::Done], false),
        }
    }

    /// returns true if we should be clearing the relevant push notifications
    /// for this notification
    pub(crate) fn should_clear_push_notifs(&self) -> bool {
        if cfg!(feature = "clear_ios_push") {
            use super::NotificationAction;
            let action = match self {
                NotificationStatus::Seen => NotificationAction::MarkSeen,
                NotificationStatus::Done(true) => NotificationAction::MarkDone,
                NotificationStatus::Done(false) | NotificationStatus::Reopen { .. } => {
                    NotificationAction::Reopen
                }
            };
            action.should_clear_push_notifications()
        } else {
            false
        }
    }
}

/// Request to update the status of one or more notifications for a user.
#[derive(Debug)]
pub struct UpdateNotificationsRequest<'a> {
    /// The user whose notifications are being updated.
    pub user_id: MacroUserIdStr<'a>,
    /// The notification IDs to update.
    pub notification_ids: &'a [Uuid],
    /// The status to set on the notifications.
    pub status: NotificationStatus,
}

/// Request to update every notification associated with any of several entities for a user.
#[derive(Debug)]
pub struct UpdateNotificationsForEntitiesRequest<'a> {
    /// The user whose notifications are being updated.
    pub user_id: MacroUserIdStr<'a>,
    /// The primary or secondary entities whose notifications should be updated.
    pub entities: Vec<Entity<'a>>,
    /// The status to set on matching notifications.
    pub status: NotificationStatus,
}

/// Optional filters for listing user notifications.
#[derive(Debug, Clone)]
pub struct NotificationListFilters {
    /// Exact states to include. Empty means no state restriction.
    pub states: Vec<super::NotificationState>,
    /// Optional user-facing notification categories to include. Empty means include all types.
    pub include_types: Vec<NotificationCategory>,
    /// Optional specific entities to include. Empty means include all entities.
    pub entities: Vec<Entity<'static>>,
}

impl NotificationListFilters {
    /// Default product behavior: list active notifications, which excludes done notifications.
    pub fn active() -> Self {
        Self {
            states: super::NotificationState::ACTIVE.to_vec(),
            include_types: Vec::new(),
            entities: Vec::new(),
        }
    }
}

/// Request to get a user's notifications filtered by event item IDs.
#[derive(Debug)]
pub struct GetNotificationsByEventItemIdsRequest<'a> {
    /// The user whose notifications to retrieve.
    pub user_id: MacroUserIdStr<'a>,
    /// The event item IDs to filter by.
    pub event_item_ids: &'a [Uuid],
    /// Maximum number of results per page (default 20, max 500).
    pub limit: Option<u32>,
    /// Cursor for pagination.
    pub cursor: pagination_types::Query<Uuid, pagination_types::CreatedAt, ()>,
    /// Filters to apply to the notification status fields.
    pub filters: NotificationListFilters,
}
