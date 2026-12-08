//! Client for delivering realtime messages and checking entity presence.

use std::{fmt::Debug, sync::Arc};

use connection_gateway_models::{MessageReceipt, UniqueMessage};
use entity_kind::Entity;
use serde::Serialize;
use serde_json::Value;

use self::http::HttpConnectionGatewayTransport;

mod calendar;
mod email;
mod http;
#[cfg(test)]
mod test;

/// Wire operations used by the connection gateway client.
// Use async_trait for the object-safe Arc<dyn ConnectionGatewayTransport>.
#[async_trait::async_trait]
pub trait ConnectionGatewayTransport: Debug + Send + Sync {
    /// Send a message to an entity.
    async fn send_message(
        &self,
        entity: Entity<'_>,
        message_type: String,
        message: Value,
    ) -> anyhow::Result<Vec<MessageReceipt>>;

    /// Send the same message to multiple entities.
    async fn batch_send_message(
        &self,
        message_type: String,
        message: Value,
        entities: Vec<Entity<'_>>,
    ) -> anyhow::Result<Vec<MessageReceipt>>;

    /// Send a distinct message to each entity.
    async fn batch_send_unique_messages(
        &self,
        messages: Vec<UniqueMessage>,
    ) -> anyhow::Result<Vec<MessageReceipt>>;

    /// Send a message to every open connection.
    async fn broadcast_message(&self, message_type: String, message: Value) -> anyhow::Result<()>;

    /// Get users interacting with the entity.
    async fn track_entity_users(&self, entity: Entity<'_>) -> anyhow::Result<Vec<String>>;
}

/// Client for communicating with the connection gateway service.
#[derive(Clone, Debug)]
pub struct ConnectionGatewayClient {
    transport: Arc<dyn ConnectionGatewayTransport>,
}

impl ConnectionGatewayClient {
    /// Create a new connection gateway client using HTTP.
    pub fn new(internal_auth_key: String, connection_gateway_url: String) -> Self {
        Self::try_new(internal_auth_key, connection_gateway_url)
            .expect("valid connection gateway client configuration")
    }

    /// Create an HTTP client, returning errors for invalid client configuration.
    pub fn try_new(
        internal_auth_key: String,
        connection_gateway_url: String,
    ) -> anyhow::Result<Self> {
        Ok(Self::with_transport(HttpConnectionGatewayTransport::new(
            internal_auth_key,
            connection_gateway_url,
        )?))
    }

    /// Create a client backed by the supplied transport.
    pub fn with_transport(transport: impl ConnectionGatewayTransport + 'static) -> Self {
        Self {
            transport: Arc::new(transport),
        }
    }

    /// Send a message to an entity.
    pub async fn send_message(
        &self,
        entity: Entity<'_>,
        message_type: String,
        message: Value,
    ) -> anyhow::Result<Vec<MessageReceipt>> {
        self.transport
            .send_message(entity, message_type, message)
            .await
    }

    /// Send a message to multiple entities.
    pub async fn batch_send_message(
        &self,
        message_type: String,
        message: Value,
        entities: Vec<Entity<'_>>,
    ) -> anyhow::Result<Vec<MessageReceipt>> {
        if entities.is_empty() {
            return Ok(Vec::new());
        }

        self.transport
            .batch_send_message(message_type, message, entities)
            .await
    }

    /// Serialize a payload and send it to multiple entities.
    pub async fn batch_send_to_entities<T: Serialize + Sync>(
        &self,
        message_type: &str,
        payload: &T,
        entities: Vec<Entity<'_>>,
    ) -> anyhow::Result<Vec<MessageReceipt>> {
        if entities.is_empty() {
            return Ok(Vec::new());
        }

        self.transport
            .batch_send_message(
                message_type.to_owned(),
                serde_json::to_value(payload)?,
                entities,
            )
            .await
    }

    /// Send unique messages to multiple entities.
    pub async fn batch_send_unique_messages(
        &self,
        messages: Vec<UniqueMessage>,
    ) -> anyhow::Result<Vec<MessageReceipt>> {
        if messages.is_empty() {
            return Ok(Vec::new());
        }

        self.transport.batch_send_unique_messages(messages).await
    }

    /// Send a message to every open connection.
    pub async fn broadcast_message(
        &self,
        message_type: String,
        message: Value,
    ) -> anyhow::Result<()> {
        self.transport
            .broadcast_message(message_type, message)
            .await
    }

    /// Get users who are interacting with a given entity.
    pub async fn track_entity_users(&self, entity: Entity<'_>) -> anyhow::Result<Vec<String>> {
        self.transport.track_entity_users(entity).await
    }
}
