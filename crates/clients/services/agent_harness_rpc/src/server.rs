//! The server side: [`add_services`] puts the harness's [`AgentRepos`] and
//! [`OwnedEntities`] implementations on a `macro_rpc` server. Only a
//! certificate of the internal CA gets a connection; each call then checks
//! that the service its certificate names may make it ([`Rpc::allows`]),
//! and answers a bare `PERMISSION_DENIED` (no domain code: a deployment
//! fault, not the user's) otherwise. Every message is converted (malformed
//! input answers `INVALID_ARGUMENT` with
//! [`ErrorCode::InvalidRequest`](crate::ErrorCode::InvalidRequest)), and
//! every [`ErrorResponse`] becomes a status carrying its code.

use std::sync::Arc;

use macro_rpc::convert::ConversionError;
use macro_rpc::error::{error_status, invalid_argument};
use macro_rpc::server::{PeerIdentity, ServerBuilder};
use tonic::{Request, Response, Status};

use crate::api::{AgentRepo, PersonaSeed, ProfileChange, ProfileCommit, RepoToken};
use crate::caller::{CallerService, Rpc};
use crate::convert;
use crate::errors::{ErrorCode, ErrorResponse, HarnessErrors};
use crate::generated as proto;
use crate::generated::agent_repos_server::AgentReposServer;
use crate::generated::owned_entities_server::OwnedEntitiesServer;
use crate::service::{AgentRepos, OwnedEntities};

/// Largest message either side encodes or decodes. Every message is small.
pub const MAX_MESSAGE_BYTES: usize = 1024 * 1024;

/// `$service`, a generated server, with the message limits and the
/// compression both sides use.
macro_rules! configured {
    ($service:expr) => {{
        let mut service = $service
            .max_decoding_message_size(MAX_MESSAGE_BYTES)
            .max_encoding_message_size(MAX_MESSAGE_BYTES);
        for encoding in macro_rpc::COMPRESSION {
            service = service
                .accept_compressed(encoding)
                .send_compressed(encoding);
        }
        service
    }};
}

/// Serve `repos` and `owned` on `server` (with the proto's descriptors, for
/// reflection).
pub fn add_services<Repos, Owned>(
    server: ServerBuilder,
    repos: Arc<Repos>,
    owned: Arc<Owned>,
) -> ServerBuilder
where
    Repos: AgentRepos<Error = ErrorResponse>,
    Owned: OwnedEntities<Error = ErrorResponse>,
{
    server
        .add_service(configured!(AgentReposServer::new(Adapter { inner: repos })))
        .add_service(configured!(OwnedEntitiesServer::new(Adapter {
            inner: owned
        })))
        .descriptor_set(crate::generated::FILE_DESCRIPTOR_SET)
}

fn status(error: ErrorResponse) -> Status {
    error_status::<HarnessErrors>(error.code, error.message)
}

/// Refuse `request` unless its connection's certificate names a service
/// that may make `rpc`.
fn authorize<Message>(request: &Request<Message>, rpc: Rpc) -> Result<(), Status> {
    let Some(peer) = PeerIdentity::of(request) else {
        return Err(refused(rpc, "the connection names no caller"));
    };
    let caller = CallerService::from_identity(peer.as_str()).map_err(|unknown| {
        tracing::warn!(identity = %peer.as_str(), rpc = <&str>::from(rpc), "unknown rpc caller");
        refused(rpc, &unknown.to_string())
    })?;
    if !rpc.allows(caller) {
        tracing::warn!(
            caller = <&str>::from(caller),
            rpc = <&str>::from(rpc),
            "rpc caller not allowed"
        );
        return Err(refused(
            rpc,
            &format!("{} may not call it", <&str>::from(caller)),
        ));
    }
    Ok(())
}

/// A refused caller is a deployment fault (a certificate or a policy row),
/// never the user's: it carries no domain code.
fn refused(rpc: Rpc, why: &str) -> Status {
    Status::permission_denied(format!("{}: {why}", <&str>::from(rpc)))
}

fn malformed(error: ConversionError) -> Status {
    invalid_argument::<HarnessErrors>(&error)
}

/// A generated server's adapter to one trait.
struct Adapter<Inner> {
    inner: Arc<Inner>,
}

#[tonic::async_trait]
impl<Repos> proto::agent_repos_server::AgentRepos for Adapter<Repos>
where
    Repos: AgentRepos<Error = ErrorResponse>,
{
    async fn create_repo(
        &self,
        request: Request<proto::CreateRepoRequest>,
    ) -> Result<Response<proto::CreateRepoResponse>, Status> {
        authorize(&request, Rpc::CreateRepo)?;
        let (repo, seed): (AgentRepo, PersonaSeed) =
            request.into_inner().try_into().map_err(malformed)?;
        let token = self.inner.create_repo(repo, seed).await.map_err(status)?;
        Ok(Response::new(proto::CreateRepoResponse {
            token: token.expose().to_owned(),
        }))
    }

    async fn ensure_repo(
        &self,
        request: Request<proto::EnsureRepoRequest>,
    ) -> Result<Response<proto::EnsureRepoResponse>, Status> {
        authorize(&request, Rpc::EnsureRepo)?;
        let (repo, seed, token): (AgentRepo, PersonaSeed, RepoToken) =
            request.into_inner().try_into().map_err(malformed)?;
        self.inner
            .ensure_repo(repo, seed, token)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::EnsureRepoResponse {}))
    }

    async fn delete_repo(
        &self,
        request: Request<proto::DeleteRepoRequest>,
    ) -> Result<Response<proto::DeleteRepoResponse>, Status> {
        authorize(&request, Rpc::DeleteRepo)?;
        // As over HTTP, an id that names no user names no repo.
        let agent = convert::macro_user_id(request.into_inner().agent_user_id, "agent_user_id")
            .map_err(|_| {
                status(ErrorResponse::new(
                    ErrorCode::NotFound,
                    "no such agent repo",
                ))
            })?;
        self.inner.delete_repo(agent).await.map_err(status)?;
        Ok(Response::new(proto::DeleteRepoResponse {}))
    }

    async fn get_voice(
        &self,
        request: Request<proto::GetVoiceRequest>,
    ) -> Result<Response<proto::GetVoiceResponse>, Status> {
        authorize(&request, Rpc::GetVoice)?;
        let request = request.into_inner();
        let repo =
            convert::agent_repo(request.agent_user_id, &request.team_id).map_err(malformed)?;
        let model = self.inner.voice(repo).await.map_err(status)?;
        Ok(Response::new(proto::GetVoiceResponse { model }))
    }

    async fn set_voice(
        &self,
        request: Request<proto::SetVoiceRequest>,
    ) -> Result<Response<proto::SetVoiceResponse>, Status> {
        authorize(&request, Rpc::SetVoice)?;
        let request = request.into_inner();
        let repo =
            convert::agent_repo(request.agent_user_id, &request.team_id).map_err(malformed)?;
        self.inner
            .set_voice(repo, request.model)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::SetVoiceResponse {}))
    }

    async fn set_profile(
        &self,
        request: Request<proto::SetProfileRequest>,
    ) -> Result<Response<proto::SetProfileResponse>, Status> {
        authorize(&request, Rpc::SetProfile)?;
        let (repo, change): (AgentRepo, ProfileChange) =
            request.into_inner().try_into().map_err(malformed)?;
        let commit = self.inner.set_profile(repo, change).await.map_err(status)?;
        Ok(Response::new(proto::SetProfileResponse {
            repo_exists: commit == ProfileCommit::Committed,
        }))
    }
}

#[tonic::async_trait]
impl<Owned> proto::owned_entities_server::OwnedEntities for Adapter<Owned>
where
    Owned: OwnedEntities<Error = ErrorResponse>,
{
    async fn purge_owned_agent_session(
        &self,
        request: Request<proto::PurgeOwnedRequest>,
    ) -> Result<Response<proto::PurgeOwnedResponse>, Status> {
        authorize(&request, Rpc::PurgeOwnedAgentSession)?;
        let (id, owner) = request.into_inner().try_into().map_err(malformed)?;
        let outcome = self
            .inner
            .purge_owned_agent_session(id, owner)
            .await
            .map_err(status)?;
        Ok(Response::new(outcome.into()))
    }

    async fn purge_owned_scheduled_action(
        &self,
        request: Request<proto::PurgeOwnedRequest>,
    ) -> Result<Response<proto::PurgeOwnedResponse>, Status> {
        authorize(&request, Rpc::PurgeOwnedScheduledAction)?;
        let (id, owner) = request.into_inner().try_into().map_err(malformed)?;
        let outcome = self
            .inner
            .purge_owned_scheduled_action(id, owner)
            .await
            .map_err(status)?;
        Ok(Response::new(outcome.into()))
    }

    async fn delete_user_agent_sessions(
        &self,
        request: Request<proto::DeleteUserEntitiesRequest>,
    ) -> Result<Response<proto::DeleteUserEntitiesResponse>, Status> {
        authorize(&request, Rpc::DeleteUserAgentSessions)?;
        let user =
            convert::macro_user_id(request.into_inner().user_id, "user_id").map_err(malformed)?;
        self.inner
            .delete_user_agent_sessions(user)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::DeleteUserEntitiesResponse {}))
    }

    async fn delete_user_scheduled_actions(
        &self,
        request: Request<proto::DeleteUserEntitiesRequest>,
    ) -> Result<Response<proto::DeleteUserEntitiesResponse>, Status> {
        authorize(&request, Rpc::DeleteUserScheduledActions)?;
        let user =
            convert::macro_user_id(request.into_inner().user_id, "user_id").map_err(malformed)?;
        self.inner
            .delete_user_scheduled_actions(user)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::DeleteUserEntitiesResponse {}))
    }

    async fn remove_agent_connections(
        &self,
        request: Request<proto::RemoveAgentConnectionsRequest>,
    ) -> Result<Response<proto::RemoveAgentConnectionsResponse>, Status> {
        authorize(&request, Rpc::RemoveAgentConnections)?;
        let agent = convert::macro_user_id(request.into_inner().agent_user_id, "agent_user_id")
            .map_err(malformed)?;
        self.inner
            .remove_agent_connections(agent)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::RemoveAgentConnectionsResponse {}))
    }
}
