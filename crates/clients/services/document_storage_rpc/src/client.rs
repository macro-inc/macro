//! The typed client for DSS account and team cleanup.

use std::time::Duration;

use macro_rpc::client::{
    ConnectError, Endpoint, Idempotency, Method, TracedChannel, traced, unary,
};
use macro_user_id::user_id::MacroUserIdStr;
use tonic::transport::Channel;
use uuid::Uuid;

use crate::errors::DssErrors;
use crate::proto::cleanup_client::CleanupClient;
use crate::proto::cleanup_server::SERVICE_NAME;
use crate::{
    Cleanup, DssRpcError, OwnedEntityPurge, StarterGuide, proto, server::MAX_MESSAGE_BYTES,
};

/// A lazy, cloneable client for the internal DSS listener.
#[derive(Clone)]
pub struct DssRpcClient(CleanupClient<TracedChannel>);

impl DssRpcClient {
    /// Configure a lazy connection with the given mTLS endpoint.
    pub fn new(endpoint: &Endpoint) -> Result<Self, ConnectError> {
        Ok(Self::over_channel(macro_rpc::client::channel(endpoint)?))
    }

    /// Build a client over an already configured channel.
    pub fn over_channel(channel: Channel) -> Self {
        let mut client = CleanupClient::new(traced(channel))
            .max_decoding_message_size(MAX_MESSAGE_BYTES)
            .max_encoding_message_size(MAX_MESSAGE_BYTES)
            .send_compressed(macro_rpc::COMPRESSION[0]);
        for encoding in macro_rpc::COMPRESSION {
            client = client.accept_compressed(encoding);
        }
        Self(client)
    }
}

const fn method(method: &'static str) -> Method {
    Method {
        service: SERVICE_NAME,
        method,
    }
}

impl Cleanup for DssRpcClient {
    type Error = DssRpcError;

    async fn delete_user_items(&self, user: &MacroUserIdStr<'_>) -> Result<(), Self::Error> {
        unary::<DssErrors, _, _, _, _>(
            method("DeleteUserItems"),
            Idempotency::Idempotent,
            Duration::from_secs(120),
            proto::DeleteUserItemsRequest {
                user: Some(user.into()),
            },
            |request| {
                let mut client = self.0.clone();
                async move { client.delete_user_items(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn purge_owned_entity(&self, request: OwnedEntityPurge) -> Result<(), Self::Error> {
        // The server keeps a purge running after disconnect. An overlapping
        // retry could release the same DOCX references twice.
        unary::<DssErrors, _, _, _, _>(
            method("PurgeOwnedEntity"),
            Idempotency::Once,
            Duration::from_secs(120),
            request.into(),
            |request| {
                let mut client = self.0.clone();
                async move { client.purge_owned_entity(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn purge_team_vault(&self, team_id: Uuid) -> Result<(), Self::Error> {
        unary::<DssErrors, _, _, _, _>(
            method("PurgeTeamVault"),
            Idempotency::Idempotent,
            Duration::from_secs(30),
            proto::PurgeTeamVaultRequest {
                team_id: team_id.to_string(),
            },
            |request| {
                let mut client = self.0.clone();
                async move { client.purge_team_vault(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn initialize_starter_docs(
        &self,
        acting_user: &MacroUserIdStr<'_>,
    ) -> Result<Option<StarterGuide>, Self::Error> {
        let response = unary::<DssErrors, _, _, _, _>(
            method("InitializeStarterDocs"),
            Idempotency::Once,
            Duration::from_secs(120),
            proto::InitializeStarterDocsRequest {
                acting_user: Some(acting_user.into()),
            },
            |request| {
                let mut client = self.0.clone();
                async move { client.initialize_starter_docs(request).await }
            },
        )
        .await?;
        Ok(response.guide.map(StarterGuide::try_from).transpose()?)
    }
}
