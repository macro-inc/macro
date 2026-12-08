//! The gRPC client: [`HarnessRpcClient`] implements [`AgentRepos`] and
//! [`OwnedEntities`] over the harness's internal gRPC listener.
//!
//! The channel's mTLS certificate is the caller's identity. Every call
//! carries a deadline, zstd compression, the caller's trace context and a
//! `rpc.client` span (`macro_rpc::client`). Every call is safe to repeat,
//! so each is retried while the harness cannot be reached.

use std::time::Duration;

use macro_rpc::client::{
    ConnectError, Credentials, Endpoint, Idempotency, Method, TracedChannel, traced, unary,
};
use macro_rpc::tls::InternalRpcCredentials;
use tonic::transport::Channel;
use uuid::Uuid;

use crate::api::{
    AgentRepo, MacroUserIdStr, Owner, PersonaSeed, ProfileChange, ProfileCommit, PurgeOutcome,
    RepoToken,
};
use crate::convert;
use crate::errors::HarnessRpcError;
use crate::generated as proto;
use crate::generated::agent_repos_client::AgentReposClient;
use crate::generated::owned_entities_client::OwnedEntitiesClient;
use crate::server::MAX_MESSAGE_BYTES;
use crate::service::{AgentRepos, OwnedEntities};

/// A repo call: a git commit or two on the harness's volume.
pub const REPO_TIMEOUT: Duration = Duration::from_secs(30);
/// Removing an agent's connections revokes each with its provider first.
const CONNECTIONS_TIMEOUT: Duration = Duration::from_secs(60);
/// Purges tear down sessions and their sandboxes.
const PURGE_TIMEOUT: Duration = Duration::from_secs(300);

const AGENT_REPOS: &str = proto::agent_repos_server::SERVICE_NAME;
const OWNED_ENTITIES: &str = proto::owned_entities_server::SERVICE_NAME;

/// How long a connect and TLS handshake may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// The harness's internal API over gRPC.
#[derive(Clone)]
pub struct HarnessRpcClient {
    repos: AgentReposClient<TracedChannel>,
    owned: OwnedEntitiesClient<TracedChannel>,
}

impl std::fmt::Debug for HarnessRpcClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("HarnessRpcClient")
            .finish_non_exhaustive()
    }
}

impl HarnessRpcClient {
    /// A client of the harness at `url` (its `AgentHarnessRpcUrl`), which
    /// must present a certificate of the CA naming `server_identity` (its
    /// `AgentHarnessRpcIdentity`), presenting `credentials`. Makes no
    /// request.
    pub fn connect(
        url: &impl std::fmt::Display,
        server_identity: &impl std::fmt::Display,
        credentials: &InternalRpcCredentials,
    ) -> Result<Self, ConnectError> {
        Self::new(&Endpoint {
            url: url.to_string(),
            credentials: Credentials::CaSigned {
                ca_bundle_pem: credentials.ca_bundle_pem.clone(),
                certificate_pem: credentials.certificate_pem.clone(),
                key_pem: credentials.private_key_pem.clone(),
                server_identity: server_identity.to_string(),
            },
            connect_timeout: CONNECT_TIMEOUT,
        })
    }

    /// A client for `endpoint`, whose client certificate identifies this
    /// service. Makes no request: it connects on the first call and
    /// reconnects as needed.
    pub fn new(endpoint: &Endpoint) -> Result<Self, ConnectError> {
        Ok(Self::over_channel(macro_rpc::client::channel(endpoint)?))
    }

    /// A client over an already built `channel` (tests use an in-memory
    /// one).
    pub fn over_channel(channel: Channel) -> Self {
        let channel = traced(channel);
        let mut repos = AgentReposClient::new(channel.clone())
            .max_decoding_message_size(MAX_MESSAGE_BYTES)
            .max_encoding_message_size(MAX_MESSAGE_BYTES)
            .send_compressed(macro_rpc::COMPRESSION[0]);
        let mut owned = OwnedEntitiesClient::new(channel)
            .max_decoding_message_size(MAX_MESSAGE_BYTES)
            .max_encoding_message_size(MAX_MESSAGE_BYTES)
            .send_compressed(macro_rpc::COMPRESSION[0]);
        for encoding in macro_rpc::COMPRESSION {
            repos = repos.accept_compressed(encoding);
            owned = owned.accept_compressed(encoding);
        }
        Self { repos, owned }
    }
}

fn method(service: &'static str, method: &'static str) -> Method {
    Method { service, method }
}

impl AgentRepos for HarnessRpcClient {
    type Error = HarnessRpcError;

    async fn create_repo(
        &self,
        repo: AgentRepo,
        seed: PersonaSeed,
    ) -> Result<RepoToken, HarnessRpcError> {
        // A retry can race an earlier attempt that still holds its token
        // rotation in flight, leaving the returned token revoked.
        let answer = unary(
            method(AGENT_REPOS, "CreateRepo"),
            Idempotency::Once,
            REPO_TIMEOUT,
            convert::create_repo_request(repo, seed),
            |request| {
                let mut client = self.repos.clone();
                async move { client.create_repo(request).await }
            },
        )
        .await?;
        Ok(convert::repo_token(answer.token, "token")?)
    }

    async fn ensure_repo(
        &self,
        repo: AgentRepo,
        seed: PersonaSeed,
        token: RepoToken,
    ) -> Result<(), HarnessRpcError> {
        unary(
            method(AGENT_REPOS, "EnsureRepo"),
            Idempotency::Idempotent,
            REPO_TIMEOUT,
            convert::ensure_repo_request(repo, seed, &token),
            |request| {
                let mut client = self.repos.clone();
                async move { client.ensure_repo(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn delete_repo(
        &self,
        agent_user_id: MacroUserIdStr<'static>,
    ) -> Result<(), HarnessRpcError> {
        unary(
            method(AGENT_REPOS, "DeleteRepo"),
            Idempotency::Idempotent,
            REPO_TIMEOUT,
            proto::DeleteRepoRequest {
                agent_user_id: agent_user_id.into(),
            },
            |request| {
                let mut client = self.repos.clone();
                async move { client.delete_repo(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn voice(&self, repo: AgentRepo) -> Result<Option<String>, HarnessRpcError> {
        let answer = unary(
            method(AGENT_REPOS, "GetVoice"),
            Idempotency::Idempotent,
            REPO_TIMEOUT,
            proto::GetVoiceRequest {
                agent_user_id: repo.agent_user_id.into(),
                team_id: repo.team_id.to_string(),
            },
            |request| {
                let mut client = self.repos.clone();
                async move { client.get_voice(request).await }
            },
        )
        .await?;
        Ok(answer.model)
    }

    async fn set_voice(&self, repo: AgentRepo, model: String) -> Result<(), HarnessRpcError> {
        unary(
            method(AGENT_REPOS, "SetVoice"),
            Idempotency::Idempotent,
            REPO_TIMEOUT,
            proto::SetVoiceRequest {
                agent_user_id: repo.agent_user_id.into(),
                team_id: repo.team_id.to_string(),
                model,
            },
            |request| {
                let mut client = self.repos.clone();
                async move { client.set_voice(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn set_profile(
        &self,
        repo: AgentRepo,
        change: ProfileChange,
    ) -> Result<ProfileCommit, HarnessRpcError> {
        let answer = unary(
            method(AGENT_REPOS, "SetProfile"),
            Idempotency::Idempotent,
            REPO_TIMEOUT,
            convert::set_profile_request(repo, change),
            |request| {
                let mut client = self.repos.clone();
                async move { client.set_profile(request).await }
            },
        )
        .await?;
        Ok(if answer.repo_exists {
            ProfileCommit::Committed
        } else {
            ProfileCommit::NoRepo
        })
    }
}

impl OwnedEntities for HarnessRpcClient {
    type Error = HarnessRpcError;

    async fn purge_owned_agent_session(
        &self,
        id: Uuid,
        owner: Owner,
    ) -> Result<PurgeOutcome, HarnessRpcError> {
        let answer = unary(
            method(OWNED_ENTITIES, "PurgeOwnedAgentSession"),
            Idempotency::Idempotent,
            PURGE_TIMEOUT,
            convert::purge_owned_request(id, owner),
            |request| {
                let mut client = self.owned.clone();
                async move { client.purge_owned_agent_session(request).await }
            },
        )
        .await?;
        Ok(answer.try_into()?)
    }

    async fn purge_owned_scheduled_action(
        &self,
        id: Uuid,
        owner: Owner,
    ) -> Result<PurgeOutcome, HarnessRpcError> {
        let answer = unary(
            method(OWNED_ENTITIES, "PurgeOwnedScheduledAction"),
            Idempotency::Idempotent,
            PURGE_TIMEOUT,
            convert::purge_owned_request(id, owner),
            |request| {
                let mut client = self.owned.clone();
                async move { client.purge_owned_scheduled_action(request).await }
            },
        )
        .await?;
        Ok(answer.try_into()?)
    }

    async fn delete_user_agent_sessions(
        &self,
        user: MacroUserIdStr<'static>,
    ) -> Result<(), HarnessRpcError> {
        unary(
            method(OWNED_ENTITIES, "DeleteUserAgentSessions"),
            Idempotency::Idempotent,
            PURGE_TIMEOUT,
            proto::DeleteUserEntitiesRequest {
                user_id: user.into(),
            },
            |request| {
                let mut client = self.owned.clone();
                async move { client.delete_user_agent_sessions(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn delete_user_scheduled_actions(
        &self,
        user: MacroUserIdStr<'static>,
    ) -> Result<(), HarnessRpcError> {
        unary(
            method(OWNED_ENTITIES, "DeleteUserScheduledActions"),
            Idempotency::Idempotent,
            PURGE_TIMEOUT,
            proto::DeleteUserEntitiesRequest {
                user_id: user.into(),
            },
            |request| {
                let mut client = self.owned.clone();
                async move { client.delete_user_scheduled_actions(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn remove_agent_connections(
        &self,
        agent: MacroUserIdStr<'static>,
    ) -> Result<(), HarnessRpcError> {
        unary(
            method(OWNED_ENTITIES, "RemoveAgentConnections"),
            Idempotency::Idempotent,
            CONNECTIONS_TIMEOUT,
            proto::RemoveAgentConnectionsRequest {
                agent_user_id: agent.into(),
            },
            |request| {
                let mut client = self.owned.clone();
                async move { client.remove_agent_connections(request).await }
            },
        )
        .await?;
        Ok(())
    }
}
