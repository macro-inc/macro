use connection_gateway_client::client::ConnectionGatewayClient;
use entity_kind::{Entity, EntityType};
use messages_core::{
    block_reactions::DocumentBlockReactionsChanged,
    delivery::{BlockReactionRealtime, MessageRealtime},
    models::MessageParent,
    ports::MessageEvent,
};
use std::collections::HashSet;

/// Shared event transport targeting individually authorized users.
#[derive(Clone)]
pub struct ConnectionGatewayMessages(pub std::sync::Arc<ConnectionGatewayClient>);

fn entity(parent: &MessageParent) -> Entity<'static> {
    let kind = match parent {
        MessageParent::Channel(_) => EntityType::Channel,
        MessageParent::Document(_) => EntityType::Document,
        MessageParent::Initiative(_) => EntityType::Initiative,
        MessageParent::CrmCompany(_) => EntityType::CrmCompany,
        MessageParent::CrmContact(_) => EntityType::CrmContact,
        MessageParent::Call(_) => EntityType::Call,
    };
    kind.with_entity_string(parent.entity_id())
}

impl MessageRealtime for ConnectionGatewayMessages {
    async fn subscribers(
        &self,
        parent: &MessageParent,
    ) -> Result<HashSet<String>, rootcause::Report> {
        self.0
            .track_entity_users(entity(parent))
            .await
            .map(|users| users.into_iter().collect())
            .map_err(|e| rootcause::report!("failed to read message subscribers: {e}"))
    }

    async fn send(
        &self,
        event: &MessageEvent,
        users: HashSet<String>,
    ) -> Result<(), rootcause::Report> {
        self.send_to_users("message_update", serde_json::to_value(event)?, users)
            .await
    }
}

impl BlockReactionRealtime for ConnectionGatewayMessages {
    async fn send_block_reactions_changed(
        &self,
        event: DocumentBlockReactionsChanged,
        users: HashSet<String>,
    ) -> Result<(), rootcause::Report> {
        self.send_to_users(
            "document_block_reactions_changed",
            serde_json::to_value(event)?,
            users,
        )
        .await
    }
}

impl ConnectionGatewayMessages {
    async fn send_to_users(
        &self,
        event_type: &str,
        payload: serde_json::Value,
        users: HashSet<String>,
    ) -> Result<(), rootcause::Report> {
        if users.is_empty() {
            return Ok(());
        }
        let targets = users
            .into_iter()
            .map(|u| EntityType::User.with_entity_string(u))
            .collect();
        self.0
            .batch_send_message(event_type.into(), payload, targets)
            .await
            .map_err(|e| rootcause::report!("failed to send message event: {e}"))?;
        Ok(())
    }
}
