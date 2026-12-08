//! WebSocket gateway adapter for real-time notification delivery.

use std::collections::HashSet;

use connection_gateway_client::{ConnectionGatewayClient, models::UniqueMessage};
use entity_kind::{Entity, EntityType};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use serde::Serialize;

use notification_core::models::{
    NotificationDelete, NotificationStatusPayload, NotificationStatusUpdate, PatchDelete,
};
use notification_core::ports::{NotificationRealtimePublisher, RealtimeSender};

/// WebSocket gateway implementation of the realtime sender port.
///
/// This adapter sends notifications to users via WebSocket connections
/// through the connection gateway service.
pub struct WebSocketGatewayAdapter<W> {
    /// Underlying connection gateway client.
    pub gateway: W,
}

/// Trait for WebSocket gateway operations.
///
/// This allows the adapter to work with different WebSocket gateway implementations.
pub trait WebSocketGatewayOps {
    /// Send a notification payload to users via WebSocket.
    ///
    /// Returns the set of user IDs that were successfully delivered to
    /// (i.e., users who had an active WebSocket connection).
    fn send_to_users<'a, T: Serialize + Send + Sync>(
        &self,
        user_ids: &[MacroUserIdStr<'a>],
        payload: &T,
    ) -> impl std::future::Future<Output = Result<HashSet<MacroUserIdStr<'static>>, Report>> + Send;
}

impl WebSocketGatewayOps for ConnectionGatewayClient {
    #[tracing::instrument(skip_all, fields(users = user_ids.len()), err)]
    async fn send_to_users<'a, T: Serialize + Send + Sync>(
        &self,
        user_ids: &[MacroUserIdStr<'a>],
        payload: &T,
    ) -> Result<HashSet<MacroUserIdStr<'static>>, Report> {
        let entities: Vec<Entity<'_>> = user_ids
            .iter()
            .map(|id| EntityType::User.with_entity_str(id.as_ref()))
            .collect();

        let receipts = self
            .batch_send_to_entities("notification", payload, entities)
            .await
            .map_err(|error| rootcause::report!(error.into_boxed_dyn_error()))?;

        // Convert receipts to user IDs that were delivered
        let delivered = receipts
            .into_iter()
            .filter(|r| r.delivery_count > 0)
            .filter_map(|r| {
                MacroUserIdStr::parse_from_str(&r.user_id)
                    .map(CowLike::into_owned)
                    .ok()
            })
            .collect();

        Ok(delivered)
    }
}

impl<W: WebSocketGatewayOps + Send + Sync + 'static> RealtimeSender for WebSocketGatewayAdapter<W> {
    async fn send_notifications<'a, T: Serialize + Send + Sync>(
        &self,
        recipients: &[MacroUserIdStr<'a>],
        notification: &T,
    ) -> Result<HashSet<MacroUserIdStr<'static>>, Report> {
        self.gateway.send_to_users(recipients, notification).await
    }
}

impl NotificationRealtimePublisher for WebSocketGatewayAdapter<ConnectionGatewayClient> {
    async fn publish_updates(&self, payload: &NotificationStatusPayload<'_>) -> Result<(), Report> {
        let messages = match payload {
            NotificationStatusPayload::NotificationForUsers { users, update } => {
                let NotificationDelete::Delete { id } = **update;
                let message_content = serde_json::to_value(NotificationStatusUpdate::new(vec![
                    PatchDelete::Delete { id },
                ]))?;
                users
                    .iter()
                    .map(|user| UniqueMessage {
                        message_type: NotificationStatusUpdate::MESSAGE_TYPE.to_owned(),
                        message_content: message_content.clone(),
                        entity: EntityType::User.with_entity_string(user.as_ref().to_owned()),
                    })
                    .collect()
            }
            NotificationStatusPayload::UserNotifications { user, updates } => {
                vec![UniqueMessage {
                    message_type: NotificationStatusUpdate::MESSAGE_TYPE.to_owned(),
                    message_content: serde_json::to_value(NotificationStatusUpdate::new(
                        updates.clone(),
                    ))?,
                    entity: EntityType::User.with_entity_string(user.as_ref().to_owned()),
                }]
            }
        };

        self.gateway
            .batch_send_unique_messages(messages)
            .await
            .map_err(|error| rootcause::report!(error.into_boxed_dyn_error()))?;
        Ok(())
    }
}
