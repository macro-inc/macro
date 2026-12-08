//! The harness's internal gRPC API (`agent_harness_rpc`): agent teammates'
//! repos and the cleanup other services ask of it, over the domains the
//! HTTP routes serve. [`InternalRpcServer`] serves it with mTLS on its own
//! port, beside the HTTP listener.

use std::sync::Arc;
use std::time::Duration;

use agent_git_core::models::AgentGitError;
use agent_git_core::ports::AgentGitService;
use agent_harness_rpc::api::{
    AgentRepo, MacroUserIdStr, Owner, PersonaSeed, ProfileChange, ProfileCommit, PurgeOutcome,
    RepoToken,
};
use agent_harness_rpc::{ErrorCode, ErrorResponse};
use agent_session_core::error::AgentSessionError;
use agent_session_core::model::AgentSessionId;
use agent_session_core::ports::AgentSessionNotificationRecipient;
use anyhow::Context as _;
use connectors_core::models::ConnectorsError;
use futures::future::BoxFuture;
use macro_env::Environment;
use macro_rpc::tls::InternalRpcCredentials;
use service_urls::AgentHarnessRpcUrl;
use shared_entity_registry::OwnedPurgeOutcome;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// How long internal calls in flight may run on at shutdown.
const INTERNAL_RPC_DRAIN_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a caller's connection lives before the server asks it to
/// reconnect. Callers reach the harness through a layer-4 NLB, which
/// balances connections, not calls: without an age a caller stays pinned
/// to one task through scale-outs and deploys.
const INTERNAL_RPC_MAX_CONNECTION_AGE: Duration = Duration::from_secs(30 * 60);
/// An aged connection's calls in flight may finish for this long: a purge
/// tears down sessions and their sandboxes.
const INTERNAL_RPC_MAX_CONNECTION_AGE_GRACE: Duration = Duration::from_secs(5 * 60);

/// The internal gRPC API's port. Locally, honor
/// `OVERRIDE_AGENT_HARNESS_RPC_URL` so parallel stacks can bind separate ports.
pub(crate) fn listen_port(environment: Environment) -> anyhow::Result<u16> {
    let url = if matches!(environment, Environment::Local) {
        AgentHarnessRpcUrl::new_for_environment(environment)?
    } else {
        AgentHarnessRpcUrl::default_for_environment(environment)
    };
    url.parse_url()
        .context("the agent harness RPC URL is invalid")?
        .port()
        .context("the agent harness RPC URL names no port")
}

/// Scheduled actions' owner removal, as the harness's scheduling runtime
/// serves it. A trait object (a boxed future, not `async_trait`) because
/// the scheduling service's type is private to that runtime.
pub(crate) trait OwnedActions: Send + Sync + 'static {
    /// Delete action `id` if `owner` holds it.
    fn purge(&self, id: Uuid, owner: Owner) -> BoxFuture<'_, anyhow::Result<OwnedPurgeOutcome>>;
    /// Delete every action `user` owns.
    fn delete_user(&self, user: MacroUserIdStr<'static>) -> BoxFuture<'_, anyhow::Result<()>>;
}

impl<Service> OwnedActions for Service
where
    Service: scheduled_action_core::ports::ScheduledActionService,
{
    fn purge(&self, id: Uuid, owner: Owner) -> BoxFuture<'_, anyhow::Result<OwnedPurgeOutcome>> {
        Box::pin(async move { self.purge_owned_action(id, &owner).await })
    }

    fn delete_user(&self, user: MacroUserIdStr<'static>) -> BoxFuture<'_, anyhow::Result<()>> {
        Box::pin(self.delete_user_actions(user))
    }
}

/// An agent teammate's connected apps, removed and revoked as the cognition
/// runtime's `/connectors` routes do. A trait object for the same reason as
/// [`OwnedActions`].
pub(crate) trait AgentConnections: Send + Sync + 'static {
    /// Remove every connection `agent` holds, running the removal hooks;
    /// the first failure once the rest are removed.
    fn remove_all(
        &self,
        agent: connectors_core::models::AgentAccount,
    ) -> BoxFuture<'_, Result<(), connectors_core::models::ConnectorsError>>;
}

impl<Connectors, Catalog, Auth> AgentConnections
    for connectors_inbound::axum_router::ConnectorsRouterState<Connectors, Catalog, Auth>
where
    Connectors: connectors_core::service::ConnectionManagementService,
    Catalog: connectors_core::discovery::ConnectorCatalogService,
    Auth: macro_authorization_core::ports::MacroAuthorizationService,
{
    fn remove_all(
        &self,
        agent: connectors_core::models::AgentAccount,
    ) -> BoxFuture<'_, Result<(), connectors_core::models::ConnectorsError>> {
        Box::pin(async move { self.remove_agent_connections(&agent).await })
    }
}

/// The internal API over the harness's domains.
pub(crate) struct HarnessRpc<Git, Sessions> {
    /// Agent teammates' repos.
    pub git: Arc<Git>,
    /// Agent sessions.
    pub sessions: Arc<Sessions>,
    /// Scheduled actions.
    pub actions: Arc<dyn OwnedActions>,
    /// Agent teammates' connections.
    pub connections: Arc<dyn AgentConnections>,
}

/// A session error as the session routes answer it: a draining replica is
/// worth retrying elsewhere, anything else failed.
fn session_error(error: &AgentSessionError, what: &'static str) -> ErrorResponse {
    match error {
        AgentSessionError::Draining(_) => ErrorResponse::new(ErrorCode::Busy, what),
        _ => {
            tracing::error!(error = ?error, "{what}");
            internal(what)
        }
    }
}

/// A connector error as the `/connectors` routes answer it.
fn connectors_error(error: &ConnectorsError) -> ErrorResponse {
    const WHAT: &str = "unable to remove the agent's connections";
    match error {
        ConnectorsError::UnknownApp(_) | ConnectorsError::NotFound(_) => {
            ErrorResponse::new(ErrorCode::NotFound, WHAT)
        }
        ConnectorsError::NeedsReauth(_) | ConnectorsError::SignedInAccountOnly(_) => {
            ErrorResponse::new(ErrorCode::Conflict, WHAT)
        }
        ConnectorsError::NonPublicServer(_)
        | ConnectorsError::NotHttps(_)
        | ConnectorsError::EmptyName => ErrorResponse::new(ErrorCode::InvalidRequest, WHAT),
        ConnectorsError::Internal(_) => {
            tracing::error!(error = ?error, "{WHAT}");
            internal(WHAT)
        }
    }
}

fn internal(what: &'static str) -> ErrorResponse {
    ErrorResponse::new(ErrorCode::Internal, what)
}

fn invalid(what: &'static str) -> ErrorResponse {
    ErrorResponse::new(ErrorCode::InvalidRequest, what)
}

/// An agent git failure as the API's code. Only the repo management calls
/// reach here, so git's push and clone refusals are internal faults.
fn git_error(error: AgentGitError) -> ErrorResponse {
    let code = match &error {
        AgentGitError::NotFound => ErrorCode::NotFound,
        AgentGitError::TeamMismatch => ErrorCode::TeamMismatch,
        AgentGitError::InvalidToken => ErrorCode::InvalidToken,
        AgentGitError::MissingCreator => ErrorCode::MissingCreator,
        AgentGitError::RepoBusy | AgentGitError::ServerBusy => ErrorCode::Busy,
        AgentGitError::NoVoice
        | AgentGitError::CloneTokenUsed
        | AgentGitError::Forbidden(_)
        | AgentGitError::RepoTooLarge { .. }
        | AgentGitError::EncodedPush
        | AgentGitError::PushRateLimited
        | AgentGitError::Internal(_) => ErrorCode::Internal,
    };
    if code == ErrorCode::Internal {
        tracing::error!(error = ?error, "agent repo request failed");
        return internal("agent repo request failed");
    }
    // The domain's messages name no secret and no user content.
    ErrorResponse::new(code, error.to_string())
}

fn seed(seed: PersonaSeed) -> Result<agent_git_core::template::PersonaSeed, ErrorResponse> {
    Ok(agent_git_core::template::PersonaSeed {
        creator_id: seed.creator_id,
        name: seed.name,
        job_description: seed.job_description,
        personality: seed.personality,
        voice: seed
            .voice
            .map(agent_git_core::voice::VoiceModel::parse)
            .transpose()
            .map_err(|_| invalid("voice is not an Aura-2 model"))?,
    })
}

fn repo_token(token: &RepoToken) -> Result<agent_credentials::RepoToken, ErrorResponse> {
    agent_credentials::RepoToken::parse(token.expose().to_owned())
        .map_err(|_| invalid("token is not a repo token"))
}

fn purge_outcome(outcome: OwnedPurgeOutcome) -> PurgeOutcome {
    match outcome {
        OwnedPurgeOutcome::Purged => PurgeOutcome::Purged,
        OwnedPurgeOutcome::OwnedElsewhere => PurgeOutcome::OwnedElsewhere,
    }
}

impl<Git, Sessions> agent_harness_rpc::AgentRepos for HarnessRpc<Git, Sessions>
where
    Git: AgentGitService,
    Sessions: AgentSessionNotificationRecipient,
{
    type Error = ErrorResponse;

    #[tracing::instrument(name = "agent_harness_rpc.create_repo", skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(repo.agent_user_id.as_ref()), team_id = %repo.team_id), err)]
    async fn create_repo(
        &self,
        repo: AgentRepo,
        persona: PersonaSeed,
    ) -> Result<RepoToken, ErrorResponse> {
        let created = self
            .git
            .create_repo(repo.agent_user_id, repo.team_id, &seed(persona)?)
            .await
            .map_err(git_error)?;
        RepoToken::new(created.token.expose()).map_err(|_| internal("minted an empty repo token"))
    }

    #[tracing::instrument(name = "agent_harness_rpc.ensure_repo", skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(repo.agent_user_id.as_ref()), team_id = %repo.team_id), err)]
    async fn ensure_repo(
        &self,
        repo: AgentRepo,
        persona: PersonaSeed,
        token: RepoToken,
    ) -> Result<(), ErrorResponse> {
        self.git
            .ensure_repo(
                repo.agent_user_id,
                repo.team_id,
                &seed(persona)?,
                repo_token(&token)?,
            )
            .await
            .map_err(git_error)?;
        Ok(())
    }

    #[tracing::instrument(name = "agent_harness_rpc.delete_repo", skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(agent_user_id.as_ref())), err)]
    async fn delete_repo(
        &self,
        agent_user_id: MacroUserIdStr<'static>,
    ) -> Result<(), ErrorResponse> {
        self.git
            .delete_repo(&agent_user_id)
            .await
            .map_err(git_error)
    }

    #[tracing::instrument(name = "agent_harness_rpc.voice", skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(repo.agent_user_id.as_ref()), team_id = %repo.team_id), err)]
    async fn voice(&self, repo: AgentRepo) -> Result<Option<String>, ErrorResponse> {
        match self.git.voice(&repo.agent_user_id, repo.team_id).await {
            Ok(voice) => Ok(Some(voice.model.into())),
            // As the HTTP route answered both with 404: no repo yet, or no
            // valid voice in it.
            Err(AgentGitError::NotFound | AgentGitError::NoVoice) => Ok(None),
            Err(error) => Err(git_error(error)),
        }
    }

    #[tracing::instrument(name = "agent_harness_rpc.set_voice", skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(repo.agent_user_id.as_ref()), team_id = %repo.team_id), err)]
    async fn set_voice(&self, repo: AgentRepo, model: String) -> Result<(), ErrorResponse> {
        let voice = agent_git_core::voice::VoiceConfig {
            model: agent_git_core::voice::VoiceModel::parse(model)
                .map_err(|_| invalid("model is not an Aura-2 model"))?,
        };
        self.git
            .set_voice(&repo.agent_user_id, repo.team_id, &voice)
            .await
            .map_err(git_error)
    }

    #[tracing::instrument(name = "agent_harness_rpc.set_profile", skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(repo.agent_user_id.as_ref()), team_id = %repo.team_id), err)]
    async fn set_profile(
        &self,
        repo: AgentRepo,
        change: ProfileChange,
    ) -> Result<ProfileCommit, ErrorResponse> {
        let change = agent_git_core::profile::ProfileChange {
            name: change.name,
            job_description: change.job_description,
        };
        match self
            .git
            .set_profile(&repo.agent_user_id, repo.team_id, &change)
            .await
        {
            Ok(()) => Ok(ProfileCommit::Committed),
            Err(AgentGitError::NotFound) => Ok(ProfileCommit::NoRepo),
            Err(error) => Err(git_error(error)),
        }
    }
}

impl<Git, Sessions> agent_harness_rpc::OwnedEntities for HarnessRpc<Git, Sessions>
where
    Git: AgentGitService,
    Sessions: AgentSessionNotificationRecipient,
{
    type Error = ErrorResponse;

    #[tracing::instrument(name = "agent_harness_rpc.purge_owned_agent_session", skip_all, fields(%id, owner.kind = ?owner.owner_type()), err)]
    async fn purge_owned_agent_session(
        &self,
        id: Uuid,
        owner: Owner,
    ) -> Result<PurgeOutcome, ErrorResponse> {
        self.sessions
            .purge_owned_session(AgentSessionId::new_from_uuid(id), &owner)
            .await
            .map(purge_outcome)
            .map_err(|error| session_error(&error, "unable to purge the owned agent session"))
    }

    #[tracing::instrument(name = "agent_harness_rpc.purge_owned_scheduled_action", skip_all, fields(%id, owner.kind = ?owner.owner_type()), err)]
    async fn purge_owned_scheduled_action(
        &self,
        id: Uuid,
        owner: Owner,
    ) -> Result<PurgeOutcome, ErrorResponse> {
        self.actions
            .purge(id, owner)
            .await
            .map(purge_outcome)
            .map_err(|error| {
                tracing::error!(error = ?error, "unable to purge the owned scheduled action");
                internal("unable to purge the owned scheduled action")
            })
    }

    #[tracing::instrument(name = "agent_harness_rpc.delete_user_agent_sessions", skip_all, err)]
    async fn delete_user_agent_sessions(
        &self,
        user: MacroUserIdStr<'static>,
    ) -> Result<(), ErrorResponse> {
        self.sessions
            .delete_user_sessions(user)
            .await
            .map_err(|error| session_error(&error, "unable to delete the user's agent sessions"))
    }

    #[tracing::instrument(
        name = "agent_harness_rpc.delete_user_scheduled_actions",
        skip_all,
        err
    )]
    async fn delete_user_scheduled_actions(
        &self,
        user: MacroUserIdStr<'static>,
    ) -> Result<(), ErrorResponse> {
        self.actions.delete_user(user).await.map_err(|error| {
            tracing::error!(error = ?error, "unable to delete the user's scheduled actions");
            internal("unable to delete the user's scheduled actions")
        })
    }

    #[tracing::instrument(name = "agent_harness_rpc.remove_agent_connections", skip_all, err)]
    async fn remove_agent_connections(
        &self,
        agent: MacroUserIdStr<'static>,
    ) -> Result<(), ErrorResponse> {
        let account = connectors_core::models::AgentAccount::new(agent).ok_or_else(|| {
            ErrorResponse::new(ErrorCode::NotAnAgent, "not an agent teammate's account")
        })?;
        self.connections
            .remove_all(account)
            .await
            .map_err(|error| connectors_error(&error))
    }
}

/// The internal gRPC API, served on its own port until [`Self::stop`].
pub(crate) struct InternalRpcServer {
    tasks: TaskTracker,
    stop: CancellationToken,
    /// Keeps the certificate expiry gauge reporting for the process's life.
    _certificate_expiry: macro_rpc::tls::CertificateExpiry,
}

impl InternalRpcServer {
    /// Serve `rpc` on `port` with mTLS under the internal CA. A certificate,
    /// key or CA bundle that does not parse, or a port already taken, fails
    /// startup.
    pub(crate) async fn start<Git, Sessions>(
        credentials: &InternalRpcCredentials,
        rpc: Arc<HarnessRpc<Git, Sessions>>,
        port: u16,
    ) -> anyhow::Result<Self>
    where
        Git: AgentGitService,
        Sessions: AgentSessionNotificationRecipient,
    {
        let certificate_expiry =
            macro_rpc::tls::report_certificate_expiry(&credentials.certificate_pem)
                .context("INTERNAL_RPC_CERTIFICATE is not a readable certificate")?;
        let tls = macro_rpc::tls::server_config(
            &credentials.ca_bundle_pem,
            &credentials.certificate_pem,
            &credentials.private_key_pem,
        )
        .context("INTERNAL_RPC_CERTIFICATE, INTERNAL_RPC_PRIVATE_KEY and INTERNAL_RPC_CA_BUNDLE do not make a TLS configuration")?;
        let settings = macro_rpc::server::ServerSettings {
            max_connection_age: Some(INTERNAL_RPC_MAX_CONNECTION_AGE),
            max_connection_age_grace: INTERNAL_RPC_MAX_CONNECTION_AGE_GRACE,
            ..Default::default()
        };
        let server = agent_harness_rpc::server::add_services(
            macro_rpc::server::ServerBuilder::new(settings),
            rpc.clone(),
            rpc,
        )
        .build()
        .await
        .context("failed to build the internal gRPC server")?;
        let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
            .await
            .with_context(|| format!("failed to bind the internal gRPC port {port}"))?;
        tracing::info!(port, "internal gRPC API listening");

        let tasks = TaskTracker::new();
        let stop = CancellationToken::new();
        tasks.spawn(server.serve_tls(listener, Arc::new(tls), tasks.clone(), stop.clone()));
        tasks.close();
        Ok(Self {
            tasks,
            stop,
            _certificate_expiry: certificate_expiry,
        })
    }

    /// Stop accepting, and wait (bounded) for the calls in flight.
    pub(crate) async fn stop(self) {
        self.stop.cancel();
        if tokio::time::timeout(INTERNAL_RPC_DRAIN_TIMEOUT, self.tasks.wait())
            .await
            .is_err()
        {
            tracing::warn!(
                timeout_seconds = INTERNAL_RPC_DRAIN_TIMEOUT.as_secs(),
                "timed out waiting for internal gRPC calls to finish"
            );
        }
    }
}
