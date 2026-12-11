//! Ingress service for sending notifications.
//!
//! This service handles the caller-facing side of notifications:
//! filtering recipients, persisting to DB, and publishing to the queue.

use crate::agent_session_settings::AgentSessionNotificationKind;
use crate::channel_settings::ChannelNotificationKind;
use crate::item_preferences::is_direct_mention;
use crate::models::apple::{APNSPushNotification, Aps};
use crate::models::device::DeviceType;
use crate::models::email_notification_digest::BulkDigestStateMachine;
use crate::models::mobile::{MessageAttributes, PushType};
use crate::models::queue_message::IngressQueueMessage;
use crate::models::queue_message::{
    APNSTargets, ClearPushIdentifier, ConnGatewayNotification, QueueMessage,
    QueueMessageNeedsStateMachine, UserApnsEndpoints,
};
use crate::models::request::{
    BuildApnsOutput, GetNotificationsByEventItemIdsRequest, NotificationListFilters,
    NotificationStatus, SendNotificationRequest, UpdateNotificationsForEntitiesRequest,
    UpdateNotificationsRequest,
};
use crate::models::{
    ACCOUNT_MANAGER_NOTICE_EVENT_TYPE, DeviceEndpoint, DisabledNotificationType, ExclusionReason,
    MobilePushRecipients, Notification, NotificationResult, NotificationStatusPayload,
    NotificationTypeName, PatchDelete, UserNotificationRow,
};
use crate::ports::{
    NoopNotificationRealtimePublisher, NotificationIngressQueue, NotificationQueue,
    NotificationRealtimePublisher, NotificationRepository, SnsEndpointManager,
};
use crate::section_settings::{
    ChannelDelivery, ChannelSectionMembership, ChannelSectionMembershipReader, NoChannelSections,
    channel_delivery,
};
use crate::service::SendNotificationError;
use ::futures::future::join_all;
use chrono::Utc;
use entity_kind::{Entity, EntityType};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use pagination_types::{CreatedAt, PaginateOn, Paginated, Query, TypeEraseCursor};
use rootcause::Report;
use rootcause::prelude::ResultExt;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The event type of a channel invite.
const CHANNEL_INVITE_EVENT_TYPE: &str = "channel_invite";
use uuid::Uuid;

/// Trait for sending notifications through the ingress service.
pub trait NotificationIngress: Send + Sync + 'static {
    /// Send a notification to the specified recipients.
    fn send_notification<
        'a,
        T: Notification + Clone + 'static,
        U: Serialize + Send + Sync + 'static,
    >(
        &'a self,
        req: SendNotificationRequest<'a, T, U>,
    ) -> impl Future<Output = Result<Option<NotificationResult<'a>>, Report<SendNotificationError>>> + Send;
}

/// Trait for reading and updating notifications.
///
/// This is separated from [`NotificationIngress`] because these operations
/// do not require the bulk-digest state machine.
pub trait NotificationReader: Send + Sync + 'static {
    /// Update notifications for a user and enqueue any required push notification clearing.
    fn update_notifications(
        &self,
        req: UpdateNotificationsRequest,
    ) -> impl Future<Output = Result<(), Report>> + Send;

    /// Update notifications and return the authoritative active rows owned by the user.
    fn update_notifications_and_return<T: DeserializeOwned + Send>(
        &self,
        req: UpdateNotificationsRequest,
    ) -> impl Future<Output = Result<Vec<UserNotificationRow<T>>, Report>> + Send;

    /// Update every active notification associated with any requested entity for a user.
    fn update_notifications_for_entities<T: DeserializeOwned + Send>(
        &self,
        req: UpdateNotificationsForEntitiesRequest,
    ) -> impl Future<Output = Result<Vec<UserNotificationRow<T>>, Report>> + Send;

    /// Get a user's non-deleted notifications, paginated.
    ///
    /// Returns at most `limit` (default 20, max 500) notifications matching
    /// the status filters, ordered by creation time descending.
    fn get_user_notifications<T: DeserializeOwned + Send>(
        &self,
        user_id: MacroUserIdStr<'_>,
        limit: Option<u32>,
        cursor: Query<Uuid, CreatedAt, ()>,
        filters: NotificationListFilters,
    ) -> impl Future<Output = Result<Paginated<UserNotificationRow<T>, String>, Report>> + Send;

    /// Get a user's non-deleted notifications filtered by event item IDs, paginated.
    fn get_user_notifications_by_event_item_ids<T: DeserializeOwned + Send>(
        &self,
        req: GetNotificationsByEventItemIdsRequest<'_>,
    ) -> impl Future<Output = Result<Paginated<UserNotificationRow<T>, String>, Report>> + Send;

    /// Get viewer-owned notifications grouped by entity, filtering before each limit.
    /// Defaults preserve the complete active edge. Metadata is deserialized from
    /// the event-type-tagged notification representation.
    fn get_entity_notifications_batch<T: DeserializeOwned + Send>(
        &self,
        user_id: MacroUserIdStr<'_>,
        entities: Vec<Entity<'static>>,
        query: crate::models::entity_query::EntityNotificationQuery,
    ) -> impl Future<Output = Result<HashMap<Entity<'static>, Vec<UserNotificationRow<T>>>, Report>> + Send;

    /// Get a single user notification by ID.
    fn get_user_notification_by_id<T: DeserializeOwned + Send>(
        &self,
        user_id: MacroUserIdStr<'_>,
        notification_id: Uuid,
    ) -> impl Future<Output = Result<Option<UserNotificationRow<T>>, Report>> + Send;

    /// Soft-delete a single user notification.
    fn delete_user_notification(
        &self,
        user_id: MacroUserIdStr<'_>,
        notification_id: Uuid,
    ) -> impl Future<Output = Result<(), Report>> + Send;

    /// Soft-delete multiple user notifications.
    fn bulk_delete_user_notifications(
        &self,
        user_id: MacroUserIdStr<'_>,
        notification_ids: &[Uuid],
    ) -> impl Future<Output = Result<(), Report>> + Send;

    /// Register a device for push notifications.
    ///
    /// Resolves the SNS platform endpoint (creating or re-enabling as needed),
    /// then upserts the device registration in the database.
    fn register_device(
        &self,
        user_id: MacroUserIdStr<'_>,
        device_token: &str,
        device_type: &DeviceType,
        native_call_capable: bool,
    ) -> impl std::future::Future<Output = Result<(), Report>> + Send;

    /// Unregister the user's device from push notifications.
    ///
    /// Deletes the user's device registrations matching the token + type, then
    /// best-effort deletes the associated SNS endpoints (an SNS failure does
    /// not fail the call — the DB rows are already gone). Succeeds when
    /// nothing matched, so logout can call this without checking prior
    /// registration state.
    fn unregister_device(
        &self,
        user_id: MacroUserIdStr<'_>,
        device_token: &str,
        device_type: &DeviceType,
    ) -> impl std::future::Future<Output = Result<(), Report>> + Send;

    /// Get all disabled notification types for a user.
    fn get_disabled_notification_types(
        &self,
        user_id: MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<DisabledNotificationType>, Report>> + Send;

    /// Disable a notification type for a user.
    fn disable_notification_type(
        &self,
        user_id: MacroUserIdStr<'_>,
        type_name: &str,
    ) -> impl Future<Output = Result<(), Report>> + Send;

    /// Re-enable a notification type for a user.
    fn enable_notification_type(
        &self,
        user_id: MacroUserIdStr<'_>,
        type_name: &str,
    ) -> impl Future<Output = Result<(), Report>> + Send;
}

/// Service for sending notifications (ingress side).
///
/// Handles recipient filtering, DB persistence, and queue publishing.
/// Does NOT handle delivery - that's done by [`super::NotificationEgressService`].
pub struct NotificationIngressService<N, Q, S, M = NoChannelSections> {
    repository: N,
    queue: Q,
    state_machine_driver: S,
    /// Which Chat sections hold a channel, for section notification settings.
    channel_sections: M,
    service_name: &'static str,
}

impl<N, Q, S, M> NotificationIngress for NotificationIngressService<N, Q, S, M>
where
    N: NotificationRepository,
    Q: NotificationQueue,
    S: BulkDigestStateMachine,
    M: ChannelSectionMembershipReader,
{
    fn send_notification<'a, T: Notification + Clone, U: Serialize + Send + Sync + 'static>(
        &'a self,
        request: SendNotificationRequest<'a, T, U>,
    ) -> impl Future<Output = Result<Option<NotificationResult<'a>>, Report<SendNotificationError>>> + Send
    {
        self.send_notification_impl(request)
    }
}

impl<N, Q, S> NotificationIngressService<N, Q, S>
where
    N: NotificationRepository,
    Q: NotificationQueue,
    S: BulkDigestStateMachine,
{
    /// Create a new ingress service. Without
    /// [`Self::with_channel_sections`], no channel is in any Chat section, so
    /// section notification settings never apply.
    pub fn new(repository: N, queue: Q, state_machine_driver: S) -> Self {
        Self {
            repository,
            queue,
            state_machine_driver,
            channel_sections: NoChannelSections,
            // The value stored as `service_sender`; the crate was `notification`
            // before the layer split, and stored rows and API clients see it.
            service_name: "notification",
        }
    }

    /// Apply users' Chat section notification settings, resolving which
    /// sections hold a channel through `channel_sections`.
    pub fn with_channel_sections<M: ChannelSectionMembershipReader>(
        self,
        channel_sections: M,
    ) -> NotificationIngressService<N, Q, S, M> {
        NotificationIngressService {
            repository: self.repository,
            queue: self.queue,
            state_machine_driver: self.state_machine_driver,
            channel_sections,
            service_name: self.service_name,
        }
    }
}

impl<N, Q, S, M> NotificationIngressService<N, Q, S, M>
where
    N: NotificationRepository,
    Q: NotificationQueue,
    S: BulkDigestStateMachine,
    M: ChannelSectionMembershipReader,
{
    /// Send a notification to the specified recipients.
    ///
    /// This method performs the following steps:
    /// 1. Filter recipients (remove sender, muted users, unsubscribed users)
    /// 2. Create notification in the database
    /// 3. Build and publish QueueMessage to SQS
    /// 4. Return result (delivery happens async via worker)
    async fn send_notification_impl<
        'a,
        T: Clone + Serialize + Send + Sync + 'static,
        U: Serialize + Send + Sync + 'static,
    >(
        &'a self,
        request: SendNotificationRequest<'a, T, U>,
    ) -> Result<Option<NotificationResult<'a>>, Report<SendNotificationError>> {
        let notification_id = request.uuid_to_write;
        let mut request = self
            .filter_recipients(request)
            .await
            .context(SendNotificationError::Other)?;

        let apns_collapse_key = request
            .build_apns
            .as_ref()
            .map(|apns| apns.attr.collapse_key.as_str());

        // Create notification in DB (with collapse key if APNS was built)
        let created = self
            .repository
            .create_notification(
                request.req.clone(),
                notification_id,
                self.service_name,
                apns_collapse_key,
            )
            .await
            .context(SendNotificationError::Other)?;

        // Completed publications and withdrawn notifications stay idempotent.
        let Some(n) = created else {
            if request.req.recipient_ids.is_empty() {
                return Ok(None);
            }
            return Ok(Some(NotificationResult {
                notification_id,
                notified_recipients: HashSet::new(),
            }));
        };

        // Do not alert again after a recipient has already acted on the stored notification.
        let n: Vec<_> = n
            .into_iter()
            .filter(|row| {
                row.state == crate::models::NotificationState::Unseen && row.deleted_at.is_none()
            })
            .collect();
        if n.is_empty() {
            self.repository
                .complete_notification_publication(notification_id)
                .await
                .context(SendNotificationError::Other)?;
            return Ok(Some(NotificationResult {
                notification_id,
                notified_recipients: HashSet::new(),
            }));
        }
        // A retry starts with the original recipients. The repository may
        // restrict them for events that require current eligibility.
        request.req.recipient_ids = n.iter().map(|row| row.owner_id.clone()).collect();
        let notified_recipients = request.req.recipient_ids.clone();
        let (queue_messages, _) = self
            .build_queue_message(notification_id, &mut request)
            .await?;

        // get the timestamp info back out of the db created values
        let first = n
            .first()
            .ok_or_else(|| rootcause::report!("create_notification returned empty Vec"))
            .context(SendNotificationError::Other)?;
        let (created_at, updated_at) = (first.created_at, first.updated_at);

        let results = join_all(
            n.into_iter()
                .map(|user_notif| self.state_machine_driver.ingest(user_notif)),
        )
        .await;

        self.queue
            .publish(
                queue_messages
                    .with_state_decisions(results)
                    .map(|msg| msg.with_timestamps(created_at, updated_at))
                    .map(QueueMessage::with_delivery_trace_context)
                    .collect(),
            )
            .await
            .context(SendNotificationError::Other)?;

        self.repository
            .complete_notification_publication(notification_id)
            .await
            .context(SendNotificationError::Other)?;

        // Return result (delivery happens async)
        Ok(Some(NotificationResult {
            notification_id,
            notified_recipients,
        }))
    }

    /// Filter recipients based on:
    /// - Sender (sender cannot receive their own notification)
    /// - Muted notifications
    /// - Unsubscribed from item (a mentions-only preference lets direct mentions through)
    /// - Notification type disabled, globally, by the notification's
    ///   channel and Chat section settings, or by the recipient's settings
    ///   for its agent session
    /// - Every Chat section holding the notification's channel muted
    ///
    /// A channel message or reply also reaches the users it @mentions whose
    /// settings turn mentions off for that channel: their mention
    /// notification is dropped, so this one tells them instead.
    #[tracing::instrument(
        name = "notification.filter_recipients",
        skip_all,
        fields(
            notification.event_type = req.req.notification.tag.as_ref(),
            recipient_count = req.req.recipient_ids.len(),
            section_settings_user_count = tracing::field::Empty,
            mention_fallback_count = tracing::field::Empty,
            excluded_count = tracing::field::Empty,
            channel_settings_excluded_count = tracing::field::Empty,
            agent_session_settings_excluded_count = tracing::field::Empty,
            section_muted_count = tracing::field::Empty,
        ),
        err
    )]
    async fn filter_recipients<'a, T, U>(
        &self,
        mut req: SendNotificationRequest<'a, T, U>,
    ) -> Result<SendNotificationRequest<'a, T, U>, Report> {
        let notification_type = req.req.notification.tag.as_ref().to_owned();
        // Security notices reach the person whatever the item's mute or
        // channel settings say.
        let security_notice = notification_type == ACCOUNT_MANAGER_NOTICE_EVENT_TYPE;
        let channel_id = settings_channel(&req.req.notification_entity, &notification_type)
            .filter(|_| !security_notice);
        let channel_kind = req
            .channel_settings_kind
            .or_else(|| notification_type.parse().ok());
        let agent_session =
            settings_agent_session(&req.req.notification_entity, &notification_type);
        let mention_fallback = std::mem::take(&mut req.mention_fallback_recipient_ids);
        let lookup_ids: Vec<_> = req
            .req
            .recipient_ids
            .iter()
            .chain(mention_fallback.iter())
            .map(CowLike::copied)
            .collect();

        // Fetch all filter data upfront, for the fallback users too.
        let (
            muted_users,
            unsubscribed_users,
            type_disabled_users,
            channel_settings,
            section_settings,
            agent_session_settings,
        ) = tokio::try_join!(
            self.repository.get_muted_users(&lookup_ids),
            async {
                if security_notice {
                    return Ok(HashSet::new());
                }
                self.repository
                    .get_unsubscribed_users(
                        &req.req.notification_entity.entity_id,
                        is_direct_mention(&notification_type),
                        &lookup_ids,
                    )
                    .await
            },
            self.repository
                .get_users_with_type_disabled(&notification_type, &lookup_ids),
            async {
                match channel_id {
                    Some(channel_id) => {
                        self.repository
                            .get_channel_notification_settings(channel_id, &lookup_ids)
                            .await
                    }
                    None => Ok(HashMap::new()),
                }
            },
            async {
                match channel_id {
                    Some(_) => {
                        self.repository
                            .get_channel_section_settings(&lookup_ids)
                            .await
                    }
                    None => Ok(HashMap::new()),
                }
            },
            async {
                match agent_session {
                    Some((session_id, _)) => {
                        self.repository
                            .get_agent_session_notification_settings(session_id, &lookup_ids)
                            .await
                    }
                    None => Ok(HashMap::new()),
                }
            },
        )?;
        tracing::Span::current().record("section_settings_user_count", section_settings.len());

        // Only users with section settings can be affected by the sections
        // holding the channel, so only they are looked up.
        let membership = match channel_id {
            Some(channel_id) if !section_settings.is_empty() => {
                let users: Vec<_> = section_settings.keys().map(CowLike::copied).collect();
                self.channel_sections
                    .memberships(channel_id, &users)
                    .await?
            }
            _ => ChannelSectionMembership::default(),
        };

        let now = Utc::now();
        let no_section_settings = BTreeMap::new();
        let delivery = |user_id: &MacroUserIdStr<'_>, kind: Option<ChannelNotificationKind>| {
            channel_delivery(
                kind,
                channel_settings.get(user_id),
                &membership.sections_for(user_id),
                section_settings
                    .get(user_id)
                    .unwrap_or(&no_section_settings),
                now,
            )
        };

        let fallback_recipients: Vec<_> = mention_fallback
            .into_iter()
            .filter(|user_id| {
                delivery(user_id, Some(ChannelNotificationKind::Mention))
                    == ChannelDelivery::TurnedOff
            })
            .collect();
        tracing::Span::current().record("mention_fallback_count", fallback_recipients.len());
        req.req.recipient_ids.extend(fallback_recipients);

        // Users without channel or section settings receive everything.
        let mut turned_off_users = HashSet::new();
        let mut section_muted_users = HashSet::new();
        for user_id in channel_settings.keys().chain(section_settings.keys()) {
            match delivery(user_id, channel_kind) {
                ChannelDelivery::Receive => {}
                ChannelDelivery::TurnedOff => {
                    turned_off_users.insert(user_id.clone());
                }
                ChannelDelivery::MutedBySections => {
                    section_muted_users.insert(user_id.clone());
                }
            }
        }

        let session_turned_off_users: HashSet<_> = agent_session
            .map(|(_, kind)| {
                agent_session_settings
                    .into_iter()
                    .filter(|(_, settings)| !settings.allows(kind))
                    .map(|(user_id, _)| user_id)
                    .collect()
            })
            .unwrap_or_default();

        let (out, excluded) = req.update_recipients(
            muted_users,
            unsubscribed_users,
            type_disabled_users,
            turned_off_users,
            section_muted_users,
            session_turned_off_users,
        );

        let count_excluded = |reason| {
            excluded
                .iter()
                .filter(|exclusion| exclusion.reason == reason)
                .count()
        };
        let span = tracing::Span::current();
        span.record("excluded_count", excluded.len());
        span.record(
            "channel_settings_excluded_count",
            count_excluded(ExclusionReason::DisabledForChannel),
        );
        span.record(
            "section_muted_count",
            count_excluded(ExclusionReason::MutedBySections),
        );
        span.record(
            "agent_session_settings_excluded_count",
            count_excluded(ExclusionReason::DisabledForAgentSession),
        );

        Ok(out)
    }

    /// Build queue messages for each delivery channel.
    ///
    /// - `send_conn_gateway`: Creates a single message for all recipients (1:M)
    /// - `build_apns`: Creates one message per recipient with their device endpoints (1:1)
    /// - `build_email`: Creates one message per recipient (1:1)
    ///   Returns `(queue_messages, apns_collapse_key)`.
    async fn build_queue_message<
        'a,
        T: Clone + Serialize + Send + Sync,
        U: Serialize + Send + Sync,
    >(
        &self,
        notification_id: Uuid,
        notification: &mut SendNotificationRequest<'a, T, U>,
    ) -> Result<
        (QueueMessageNeedsStateMachine<'a, T, U>, Option<String>),
        Report<SendNotificationError>,
    > {
        let mut messages = Vec::new();
        let mut apns_collapse_key = None;
        let typename = &notification.req.notification.tag;

        // Connection gateway: 1:M (single message for all recipients)
        if notification.send_conn_gateway {
            messages.push(QueueMessage::new_from_conn_gateway(
                ConnGatewayNotification::clone_from_request(notification_id, notification),
            ));
        }

        // Mobile push: one message with all platforms grouped by recipient.
        if let Some(build_apns) = notification.build_apns.take() {
            let recipients_vec: Vec<_> = notification.req.recipient_ids.iter().cloned().collect();
            let mut device_endpoints = self
                .repository
                .get_device_endpoints(&recipients_vec)
                .await
                .context(SendNotificationError::Other)?;

            if let Some(preference) = build_apns.preference {
                let opted_out = self
                    .repository
                    .get_users_with_type_disabled(preference.type_name(), &recipients_vec)
                    .await
                    .context(SendNotificationError::Other)?;
                device_endpoints.retain(|user_id, _| !opted_out.contains(user_id));
                tracing::debug!(
                    preference = preference.type_name(),
                    opted_out_count = opted_out.len(),
                    "applied mobile push preference"
                );
            }

            let mobile_endpoints =
                group_mobile_endpoints(device_endpoints, &notification.mobile_push_exclusions);

            if !mobile_endpoints.is_empty() {
                let BuildApnsOutput { notif, attr, .. } = build_apns;
                apns_collapse_key = Some(attr.collapse_key.clone());
                messages.push(QueueMessage::new_from_apns(
                    APNSTargets {
                        notif,
                        attributes: attr,
                        ios_device_endpoints: mobile_endpoints,
                    },
                    typename,
                ));
            }
        }

        // Email: 1:1 (one message per recipient)
        if let Some(ref build_email) = notification.build_email {
            for recipient in &notification.req.recipient_ids {
                let email_content = build_email.clone();
                messages.push(QueueMessage::new_from_email(
                    email_content.with_recipient(recipient.clone()),
                    typename,
                ));
            }
        }

        Ok((
            QueueMessageNeedsStateMachine::new(messages),
            apns_collapse_key,
        ))
    }

    /// Process a type-erased notification request from the ingress queue.
    ///
    /// This accepts `serde_json::Value` types (deserialized from the ingress
    /// queue) and calls `send_notification_impl` directly, bypassing the
    /// `T: Notification` trait bound on the public trait method.
    pub async fn process_from_queue<'a>(
        &'a self,
        request: SendNotificationRequest<'a, serde_json::Value, serde_json::Value>,
    ) -> Result<Option<NotificationResult<'a>>, Report<SendNotificationError>> {
        self.send_notification_impl(request).await
    }
}

/// The channel whose notification settings apply to this notification:
/// every channel notification except an invite, which reaches people as they
/// join, before any setting of theirs could hold the channel.
fn settings_channel(entity: &Entity<'_>, event_type: &str) -> Option<Uuid> {
    if entity.entity_type != EntityType::Channel || event_type == CHANNEL_INVITE_EVENT_TYPE {
        return None;
    }

    entity.entity_id.parse().ok()
}

/// The agent session whose notification settings apply to this
/// notification, with the kind that decides it: one of the session's own
/// notifications, or a ping linking to it.
fn settings_agent_session(
    entity: &Entity<'_>,
    event_type: &str,
) -> Option<(Uuid, AgentSessionNotificationKind)> {
    if entity.entity_type != EntityType::AgentSession {
        return None;
    }

    Some((entity.entity_id.parse().ok()?, event_type.parse().ok()?))
}

/// A lightweight [`NotificationIngress`] implementation that serializes
/// the request and publishes to an ingress queue.
///
/// Callers only need a queue client — no database, Redis, or state-machine
/// dependencies. A worker in `notification_service` picks up messages from
/// this queue and processes them through [`NotificationIngressService`].
///
/// `send_notification` always returns `Ok(None)` because the actual
/// processing is deferred to the worker.
#[derive(Clone)]
pub struct SqsNotificationIngress<Q> {
    /// the inner queue
    pub queue: Q,
}

impl<Q: NotificationIngressQueue> NotificationIngress for SqsNotificationIngress<Q> {
    async fn send_notification<
        'a,
        T: Notification + Clone,
        U: Serialize + Send + Sync + 'static,
    >(
        &'a self,
        req: SendNotificationRequest<'a, T, U>,
    ) -> Result<Option<NotificationResult<'a>>, Report<SendNotificationError>> {
        let message =
            IngressQueueMessage::from_request(&req).context(SendNotificationError::Other)?;
        self.queue
            .publish(message)
            .await
            .context(SendNotificationError::Other)?;
        Ok(None)
    }
}

/// Configuration for SNS platform ARNs.
pub struct PlatformArnConfig {
    /// SNS platform ARN for iOS (APNS).
    pub apns_platform_arn: String,
    /// SNS platform ARN for Android (FCM).
    pub fcm_platform_arn: String,
    /// SNS platform ARN for iOS VoIP (APNS_VOIP).
    pub apns_voip_platform_arn: String,
}

/// Service for reading and updating notifications.
///
/// Handles notification queries, status updates, and deletion.
/// Does not require a bulk-digest state machine.
pub struct NotificationReaderService<N, Q, S, R = NoopNotificationRealtimePublisher> {
    /// Notification repository.
    pub repository: N,
    /// Queue used to enqueue notification work.
    pub queue: Q,
    /// SNS endpoint manager.
    pub sns_endpoint: S,
    /// Platform ARN configuration.
    pub platform_config: PlatformArnConfig,
    /// Realtime update publisher.
    pub realtime: R,
}

impl<N, Q, S, R> NotificationReaderService<N, Q, S, R>
where
    N: NotificationRepository,
    Q: NotificationQueue,
    S: SnsEndpointManager,
    R: NotificationRealtimePublisher,
{
    /// Update notification status for a user and optionally enqueue push notification clearing.
    ///
    /// This method performs the following steps:
    /// 1. Update the notification status in the database (seen/done/undone)
    /// 2. If the status change should clear push notifications:
    ///    a. Look up collapse keys for the given notifications
    ///    b. Look up the user's iOS device endpoints
    ///    c. Publish silent background push messages to clear badges on devices
    #[tracing::instrument(err, skip(self))]
    async fn update_notifications_impl<T: DeserializeOwned + Send>(
        &self,
        req: UpdateNotificationsRequest<'_>,
    ) -> Result<Vec<UserNotificationRow<T>>, Report> {
        let changed = match &req.status {
            NotificationStatus::Seen => {
                self.repository
                    .mark_notifications_seen(req.user_id.copied(), req.notification_ids)
                    .await?
            }
            NotificationStatus::Done(done) => {
                self.repository
                    .mark_notifications_done(&req.user_id, req.notification_ids, *done)
                    .await?
            }
            NotificationStatus::Reopen { unseen } => {
                self.repository
                    .reopen_notifications(&req.user_id, req.notification_ids, unseen)
                    .await?
            }
        };

        if !changed.is_empty() {
            let updates = changed
                .iter()
                .map(|notification| PatchDelete::Patch {
                    diff: Cow::Borrowed(notification),
                })
                .collect();
            let payload = NotificationStatusPayload::UserNotifications {
                user: req.user_id.copied(),
                updates,
            };
            if let Err(err) = self.realtime.publish_updates(&payload).await {
                tracing::warn!(error = ?err, "failed to publish notification status realtime update");
            }
        }

        if changed.is_empty() || !req.status.should_clear_push_notifs() {
            return deserialize_updated_notifications(changed);
        }

        // Only clear notifications the repository confirmed belong to this user.
        let notification_ids: Vec<_> = changed.iter().map(|row| row.notification_id).collect();
        let notifications_with_keys = self
            .repository
            .get_basic_notifications(&notification_ids)
            .await?;

        if notifications_with_keys.is_empty() {
            return deserialize_updated_notifications(changed);
        }

        let device_endpoints = self
            .repository
            .get_device_endpoints(&[req.user_id.copied()])
            .await?;

        let mobile_endpoints =
            group_mobile_endpoints(device_endpoints, &MobilePushRecipients::default());

        if mobile_endpoints.is_empty() {
            return deserialize_updated_notifications(changed);
        }

        // A channel's notifications commonly share a collapse key. Clear each push once,
        // rather than enqueueing an identical background push for every historical row.
        let collapse_keys: HashSet<_> = notifications_with_keys
            .into_iter()
            .map(|notification| notification.apns_collapse_key)
            .collect();
        let messages: Vec<QueueMessage<'_, ClearPushIdentifier, ClearPushIdentifier>> =
            collapse_keys
                .into_iter()
                .map(|collapse_key| {
                    let notif = ClearPushIdentifier {
                        identifier: collapse_key.clone(),
                    };

                    let typename = NotificationTypeName::new_from_notif(&notif);

                    QueueMessage::new_from_apns(
                        APNSTargets {
                            notif: APNSPushNotification {
                                aps: Aps {
                                    content_available: Some(1),
                                    sound: None,
                                    ..Default::default()
                                },
                                push_notification_data: notif.clone(),
                            },
                            attributes: MessageAttributes {
                                push_type: PushType::Background,
                                collapse_key,
                            },
                            ios_device_endpoints: mobile_endpoints.clone(),
                        },
                        &typename,
                    )
                })
                .collect();

        self.queue.publish(messages).await?;

        deserialize_updated_notifications(changed)
    }
}

/// Group a user's registered devices into push targets, dropping users with
/// no push-capable device. VoIP endpoints are delivered separately.
fn group_mobile_endpoints(
    device_endpoints: HashMap<MacroUserIdStr<'static>, Vec<DeviceEndpoint>>,
    exclusions: &MobilePushRecipients,
) -> HashMap<MacroUserIdStr<'static>, UserApnsEndpoints> {
    device_endpoints
        .into_iter()
        .filter_map(|(user_id, endpoints)| {
            let mut ios = Vec::new();
            let mut android = Vec::new();
            for endpoint in endpoints {
                match endpoint {
                    DeviceEndpoint::Ios(arn) => ios.push(arn),
                    DeviceEndpoint::Android(arn) => android.push(arn),
                    DeviceEndpoint::AndroidNativeCall(arn)
                        if !exclusions.android.contains(&user_id) =>
                    {
                        android.push(arn)
                    }
                    DeviceEndpoint::AndroidNativeCall(_) => {}
                    DeviceEndpoint::IosVoip(_) => {}
                }
            }
            if exclusions.ios.contains(&user_id) {
                ios.clear();
            }
            if ios.is_empty() && android.is_empty() {
                return None;
            }
            Some((
                user_id,
                UserApnsEndpoints {
                    endpoints: ios,
                    android_endpoints: android,
                    digest_state: None,
                },
            ))
        })
        .collect()
}

/// Deserialize updated rows from their persisted event-tagged metadata representation.
fn deserialize_updated_notifications<T: DeserializeOwned>(
    notifications: Vec<UserNotificationRow<serde_json::Value>>,
) -> Result<Vec<UserNotificationRow<T>>, Report> {
    Ok(notifications
        .into_iter()
        .filter_map(|notification| {
            let notification_id = notification.notification_id;
            let notification_event_type = notification.notification_event_type.clone();
            match notification.into_tagged().deserialize_metadata::<T>() {
                Ok(notification) => Some(notification),
                Err(error) => {
                    tracing::warn!(
                        error = ?error,
                        %notification_id,
                        notification_event_type,
                        "skipping updated notification with invalid metadata"
                    );
                    None
                }
            }
        })
        .collect())
}

impl<N, Q, S, R> NotificationReader for NotificationReaderService<N, Q, S, R>
where
    N: NotificationRepository,
    Q: NotificationQueue,
    S: SnsEndpointManager,
    R: NotificationRealtimePublisher,
{
    async fn update_notifications(
        &self,
        req: UpdateNotificationsRequest<'_>,
    ) -> Result<(), Report> {
        self.update_notifications_impl::<serde_json::Value>(req)
            .await
            .map(|_| ())
    }

    #[tracing::instrument(err, skip(self))]
    async fn update_notifications_and_return<T: DeserializeOwned + Send>(
        &self,
        req: UpdateNotificationsRequest<'_>,
    ) -> Result<Vec<UserNotificationRow<T>>, Report> {
        self.update_notifications_impl(req).await
    }

    #[tracing::instrument(err, skip(self))]
    async fn update_notifications_for_entities<T: DeserializeOwned + Send>(
        &self,
        req: UpdateNotificationsForEntitiesRequest<'_>,
    ) -> Result<Vec<UserNotificationRow<T>>, Report> {
        let notification_ids = self
            .repository
            .get_notification_ids_for_entities(req.user_id.copied(), &req.entities, &req.status)
            .await?;

        if notification_ids.is_empty() {
            return Ok(Vec::new());
        }

        self.update_notifications_impl(UpdateNotificationsRequest {
            user_id: req.user_id,
            notification_ids: &notification_ids,
            status: req.status,
        })
        .await
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_user_notifications<T: DeserializeOwned + Send>(
        &self,
        user_id: MacroUserIdStr<'_>,
        limit: Option<u32>,
        cursor: Query<Uuid, CreatedAt, ()>,
        filters: NotificationListFilters,
    ) -> Result<Paginated<UserNotificationRow<T>, String>, Report> {
        let limit = limit.unwrap_or(20).min(500);

        let rows = self
            .repository
            .get_user_notifications::<T>(user_id, limit, cursor, filters)
            .await?;

        let paginated = rows
            .into_iter()
            .paginate_on(limit as usize, CreatedAt)
            .into_page()
            .type_erase();

        Ok(paginated)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_user_notifications_by_event_item_ids<T: DeserializeOwned + Send>(
        &self,
        req: GetNotificationsByEventItemIdsRequest<'_>,
    ) -> Result<Paginated<UserNotificationRow<T>, String>, Report> {
        let limit = req.limit.unwrap_or(20).min(500);

        let rows = self
            .repository
            .get_user_notifications_by_event_item_ids::<T>(
                req.user_id,
                req.event_item_ids,
                limit,
                req.cursor,
                req.filters,
            )
            .await?;

        let paginated = rows
            .into_iter()
            .paginate_on(limit as usize, CreatedAt)
            .into_page()
            .type_erase();

        Ok(paginated)
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn get_entity_notifications_batch<T: DeserializeOwned + Send>(
        &self,
        user_id: MacroUserIdStr<'_>,
        entities: Vec<Entity<'static>>,
        query: crate::models::entity_query::EntityNotificationQuery,
    ) -> Result<HashMap<Entity<'static>, Vec<UserNotificationRow<T>>>, Report> {
        query.validate()?;
        Ok(self
            .repository
            .get_entity_notifications_batch(user_id, entities, query)
            .await?
            .into_iter()
            .map(|(entity, notifications)| {
                let notifications = notifications
                    .into_iter()
                    .filter_map(|notification| {
                        let notification_id = notification.notification_id;
                        let notification_event_type = notification.notification_event_type.clone();
                        match notification.into_tagged().deserialize_metadata::<T>() {
                            Ok(notification) => Some(notification),
                            Err(error) => {
                                tracing::warn!(
                                    error = ?error,
                                    %notification_id,
                                    notification_event_type,
                                    entity_type = ?entity.entity_type,
                                    entity_id = %entity.entity_id,
                                    "skipping notification with invalid metadata"
                                );
                                None
                            }
                        }
                    })
                    .collect();

                (entity, notifications)
            })
            .collect())
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_user_notification_by_id<T: DeserializeOwned + Send>(
        &self,
        user_id: MacroUserIdStr<'_>,
        notification_id: Uuid,
    ) -> Result<Option<UserNotificationRow<T>>, Report> {
        self.repository
            .get_user_notification_by_id::<T>(user_id, notification_id)
            .await
    }

    #[tracing::instrument(err, skip(self))]
    async fn delete_user_notification(
        &self,
        user_id: MacroUserIdStr<'_>,
        notification_id: Uuid,
    ) -> Result<(), Report> {
        self.repository
            .delete_user_notification(user_id, notification_id)
            .await
    }

    #[tracing::instrument(err, skip(self))]
    async fn bulk_delete_user_notifications(
        &self,
        user_id: MacroUserIdStr<'_>,
        notification_ids: &[Uuid],
    ) -> Result<(), Report> {
        self.repository
            .bulk_delete_user_notifications(user_id, notification_ids)
            .await
    }

    #[tracing::instrument(err, skip(self))]
    async fn register_device(
        &self,
        user_id: MacroUserIdStr<'_>,
        device_token: &str,
        device_type: &DeviceType,
        native_call_capable: bool,
    ) -> Result<(), Report> {
        let platform_arn: &str = match device_type {
            DeviceType::Ios => self.platform_config.apns_platform_arn.as_str(),
            DeviceType::Android => self.platform_config.fcm_platform_arn.as_str(),
            DeviceType::IosVoip => self.platform_config.apns_voip_platform_arn.as_str(),
        };

        // Get endpoint if exists, otherwise create new one
        let endpoint = match self
            .repository
            .get_device_endpoint(device_token, device_type)
            .await
        {
            Ok(Some(endpoint)) => endpoint,
            _ => {
                self.sns_endpoint
                    .create_platform_endpoint(platform_arn, device_token)
                    .await?
            }
        };

        // Verify endpoint validity, update or create new endpoint if needed
        let endpoint = match self.sns_endpoint.get_endpoint_attributes(&endpoint).await {
            Err(_) => {
                self.sns_endpoint
                    .create_platform_endpoint(platform_arn, device_token)
                    .await?
            }
            Ok(attributes) => match (attributes.get("Enabled"), attributes.get("Token")) {
                (Some(endpoint_enabled), Some(endpoint_token))
                    if endpoint_enabled == "false" || endpoint_token != device_token =>
                {
                    self.sns_endpoint
                        .set_endpoint_attributes(
                            &endpoint,
                            HashMap::from([
                                ("Enabled".to_string(), "true".to_string()),
                                ("Token".to_string(), device_token.to_string()),
                            ]),
                        )
                        .await?;

                    endpoint
                }
                _ => endpoint,
            },
        };

        self.repository
            .upsert_device(
                user_id,
                device_token,
                &endpoint,
                device_type,
                native_call_capable && matches!(device_type, DeviceType::Android),
            )
            .await?;

        // A device token must map to a single registration. When SNS minted a
        // different endpoint for this token in the past (e.g. under another
        // user), those rows would keep receiving that user's notifications on
        // this device — remove them and their SNS endpoints.
        let stale_endpoints = self
            .repository
            .delete_stale_devices_by_token(device_token, device_type, &endpoint)
            .await?;
        for stale_endpoint in stale_endpoints {
            let _ = self
                .sns_endpoint
                .delete_endpoint(&stale_endpoint)
                .await
                .inspect_err(|e| {
                    tracing::warn!(error=?e, endpoint = %stale_endpoint, "failed to delete stale SNS endpoint");
                });
        }

        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    async fn unregister_device(
        &self,
        user_id: MacroUserIdStr<'_>,
        device_token: &str,
        device_type: &DeviceType,
    ) -> Result<(), Report> {
        let endpoints = self
            .repository
            .delete_user_devices_by_token(user_id, device_token, device_type)
            .await?;

        // The DB rows are gone, so the unregistration has already succeeded;
        // SNS endpoint deletion is best-effort cleanup and must not fail the
        // call or abort the remaining endpoints.
        for endpoint in endpoints {
            let _ = self
                .sns_endpoint
                .delete_endpoint(&endpoint)
                .await
                .inspect_err(|e| {
                    tracing::warn!(error=?e, endpoint = %endpoint, "failed to delete SNS endpoint during unregister");
                });
        }

        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_disabled_notification_types(
        &self,
        user_id: MacroUserIdStr<'_>,
    ) -> Result<Vec<DisabledNotificationType>, Report> {
        self.repository
            .get_disabled_notification_types(user_id)
            .await
    }

    #[tracing::instrument(err, skip(self))]
    async fn disable_notification_type(
        &self,
        user_id: MacroUserIdStr<'_>,
        type_name: &str,
    ) -> Result<(), Report> {
        self.repository
            .disable_notification_type(user_id, type_name)
            .await
    }

    #[tracing::instrument(err, skip(self))]
    async fn enable_notification_type(
        &self,
        user_id: MacroUserIdStr<'_>,
        type_name: &str,
    ) -> Result<(), Report> {
        self.repository
            .enable_notification_type(user_id, type_name)
            .await
    }
}
