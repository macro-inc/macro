//! The gRPC client: [`DocumentStorageRpcClient`] implements [`Cleanup`] and
//! [`Search`] over the document storage service's internal gRPC listener.
//!
//! The channel's mTLS certificate is the caller's identity. Every call carries
//! a deadline, zstd compression, the caller's trace context, and an
//! `rpc.client` span via the `macro_rpc_build`-generated [`CleanupRpcClient`]
//! and [`SearchRpcClient`].

use std::time::Duration;

use macro_rpc::client::{ConnectError, Credentials, Endpoint, Idempotency, traced};
use macro_user_id::user_id::MacroUserIdStr;
use search_types::channel::ChannelNameSearchResponse;
use search_types::unified::UnifiedSearchResponse;
use service_urls::{DocumentStorageServiceRpcIdentity, DocumentStorageServiceRpcUrl};
use tonic::transport::Channel;
use uuid::Uuid;

use crate::generated as proto;
use crate::generated::{CleanupRpcClient, SearchRpcClient};
use crate::{
    CLEANUP_MAX_MESSAGE_BYTES, ChannelNameSearchQuery, Cleanup, DssErrors, DssRpcError,
    OwnedEntityPurge, SEARCH_MAX_MESSAGE_BYTES, Search, StarterGuide, UnifiedSearchQuery,
};

/// Default per-call deadline for search and short cleanup RPCs.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// Account and owned-entity deletion can fan out across many items.
const CLEANUP_TIMEOUT: Duration = Duration::from_secs(300);
/// Vault erasure acquires the team lease and calls OpenBao.
const VAULT_PURGE_TIMEOUT: Duration = Duration::from_secs(30);
/// Starter doc initialization creates multiple documents, tags, mentions, and favorites.
const STARTER_DOCS_TIMEOUT: Duration = Duration::from_secs(60);
/// How long a connect and TLS handshake may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

pub use macro_rpc::tls::InternalRpcCredentials;

/// A document storage internal RPC client authenticated with the caller's service leaf.
#[derive(Clone)]
pub struct DocumentStorageRpcClient {
    cleanup: CleanupRpcClient,
    search: SearchRpcClient,
    timeout: Duration,
}

impl std::fmt::Debug for DocumentStorageRpcClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DocumentStorageRpcClient")
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

impl DocumentStorageRpcClient {
    /// Set up a lazy mTLS connection to `url`, verifying `server_identity`,
    /// presenting `credentials`. Makes no request until the first call.
    pub fn connect(
        url: &DocumentStorageServiceRpcUrl,
        server_identity: &DocumentStorageServiceRpcIdentity,
        credentials: &InternalRpcCredentials,
    ) -> Result<Self, ConnectError> {
        Self::new(&Endpoint {
            url: url.to_string(),
            credentials: Credentials::CaSigned {
                certificate_pem: credentials.certificate_pem.clone(),
                key_pem: credentials.private_key_pem.clone(),
                ca_bundle_pem: credentials.ca_bundle_pem.clone(),
                server_identity: server_identity.to_string(),
            },
            connect_timeout: CONNECT_TIMEOUT,
        })
    }

    /// A client for `endpoint`. Makes no request: it connects on the first
    /// call and reconnects as needed.
    pub fn new(endpoint: &Endpoint) -> Result<Self, ConnectError> {
        Ok(Self::over_channel(macro_rpc::client::channel(endpoint)?))
    }

    /// A client over an already built `channel` (tests use an in-memory one).
    pub fn over_channel(channel: Channel) -> Self {
        let channel = traced(channel);
        Self {
            cleanup: CleanupRpcClient::new(channel.clone(), CLEANUP_MAX_MESSAGE_BYTES),
            search: SearchRpcClient::new(channel, SEARCH_MAX_MESSAGE_BYTES),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// The same client with another per-call deadline for search calls.
    pub fn with_timeout(&self, timeout: Duration) -> Self {
        Self {
            timeout,
            ..self.clone()
        }
    }
}

impl Cleanup for DocumentStorageRpcClient {
    type Error = DssRpcError;

    async fn delete_user_items(&self, user: &MacroUserIdStr<'_>) -> Result<(), Self::Error> {
        self.cleanup
            .delete_user_items::<DssErrors>(
                Idempotency::Idempotent,
                CLEANUP_TIMEOUT,
                proto::DeleteUserItemsRequest {
                    user: Some(user.into()),
                },
            )
            .await?;
        Ok(())
    }

    async fn purge_owned_entity(&self, request: OwnedEntityPurge) -> Result<(), Self::Error> {
        self.cleanup
            .purge_owned_entity::<DssErrors>(Idempotency::Once, CLEANUP_TIMEOUT, request.into())
            .await?;
        Ok(())
    }

    async fn delete_team_passwords(&self, team_id: Uuid) -> Result<(), Self::Error> {
        self.cleanup
            .delete_team_passwords::<DssErrors>(
                Idempotency::Idempotent,
                VAULT_PURGE_TIMEOUT,
                proto::DeleteTeamPasswordsRequest {
                    team_id: team_id.to_string(),
                },
            )
            .await?;
        Ok(())
    }

    async fn initialize_starter_docs(
        &self,
        acting_user: &MacroUserIdStr<'_>,
        id_seed: Uuid,
    ) -> Result<Option<StarterGuide>, Self::Error> {
        let reply = self
            .cleanup
            .initialize_starter_docs::<DssErrors>(
                Idempotency::Once,
                STARTER_DOCS_TIMEOUT,
                proto::InitializeStarterDocsRequest {
                    acting_user: Some(acting_user.into()),
                    id_seed: Some(id_seed.to_string()),
                },
            )
            .await?;
        Ok(reply.guide.map(TryInto::try_into).transpose()?)
    }
}

impl Search for DocumentStorageRpcClient {
    type Error = DssRpcError;

    async fn search_unified(
        &self,
        query: UnifiedSearchQuery,
    ) -> Result<UnifiedSearchResponse, Self::Error> {
        let reply = self
            .search
            .search_unified::<DssErrors>(Idempotency::Idempotent, self.timeout, query.into())
            .await?;
        Ok(reply.try_into()?)
    }

    async fn search_channel_names(
        &self,
        query: ChannelNameSearchQuery,
    ) -> Result<ChannelNameSearchResponse, Self::Error> {
        let reply = self
            .search
            .search_channel_names::<DssErrors>(Idempotency::Idempotent, self.timeout, query.into())
            .await?;
        Ok(reply.try_into()?)
    }
}
