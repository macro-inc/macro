//! Internal mTLS gRPC server (`Cleanup` + `Search`) for `document_storage_service`
//! on port `8447`.

use std::{future::Future, net::SocketAddr, sync::Arc, time::Duration};

use anyhow::Context;
use document_storage_rpc::{
    Cleanup, ErrorCode, ErrorResponse, OwnedEntityKind, OwnedEntityPurge, StarterGuide,
};
use entity_registry_core::{OwnedPurgeOutcome, Owner, PurgeOwnedEntity, RegisteredEntityType};
use macro_rpc::server::{ServerBuilder, ServerSettings};
use macro_rpc::tls::InternalRpcCredentials;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use passwords_core::models::{Error as VaultError, TeamId};
use service_urls::DocumentStorageServiceRpcUrl;
use tokio::net::TcpListener;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::Instrument;
use uuid::Uuid;

use crate::api::context::ApiContext;

pub(crate) mod search;
pub(crate) mod starter_docs;

/// Re-spread long-lived HTTP/2 connections behind the L4 NLB across tasks and
/// let callers present rotated certificates.
const MAX_CONNECTION_AGE: Duration = Duration::from_secs(30 * 60);
/// Grace window after GOAWAY before dropping connections, sized shorter than
/// [`DRAIN_TIMEOUT`] so slow connections close cleanly inside the drain window.
const MAX_CONNECTION_AGE_GRACE: Duration = Duration::from_secs(15);
/// Hard cap on waiting for in-flight RPC tasks during shutdown.
pub(crate) const DRAIN_TIMEOUT: Duration = Duration::from_secs(20);

const _: () = assert!(MAX_CONNECTION_AGE_GRACE.as_secs() < DRAIN_TIMEOUT.as_secs());

/// Owning services invoked by `Cleanup/PurgeOwnedEntity`, one per kind DSS owns.
pub(crate) struct OwnedPurgeState<D, C, P> {
    documents: Arc<D>,
    chats: Arc<C>,
    projects: Arc<P>,
}

impl<D, C, P> OwnedPurgeState<D, C, P> {
    pub(crate) fn new(documents: Arc<D>, chats: Arc<C>, projects: Arc<P>) -> Self {
        Self {
            documents,
            chats,
            projects,
        }
    }
}

impl<D, C, P> Clone for OwnedPurgeState<D, C, P> {
    fn clone(&self) -> Self {
        Self {
            documents: Arc::clone(&self.documents),
            chats: Arc::clone(&self.chats),
            projects: Arc::clone(&self.projects),
        }
    }
}

impl<D, C, P> OwnedPurgeState<D, C, P>
where
    D: PurgeOwnedEntity + 'static,
    C: PurgeOwnedEntity + 'static,
    P: PurgeOwnedEntity + 'static,
{
    async fn purge(
        &self,
        kind: OwnedEntityKind,
        entity_id: Uuid,
        owner: &Owner,
    ) -> Result<OwnedPurgeOutcome, ErrorResponse> {
        let entity_type = match kind {
            OwnedEntityKind::Document => RegisteredEntityType::Document,
            OwnedEntityKind::Chat => RegisteredEntityType::Chat,
            OwnedEntityKind::Project => RegisteredEntityType::Project,
        };
        let result = match entity_type {
            RegisteredEntityType::Document => self.documents.purge_owned(entity_id, owner).await,
            RegisteredEntityType::Chat => self.chats.purge_owned(entity_id, owner).await,
            RegisteredEntityType::Project => self.projects.purge_owned(entity_id, owner).await,
            RegisteredEntityType::AgentSession
            | RegisteredEntityType::ScheduledAction
            | RegisteredEntityType::ExternalChat => {
                return Err(ErrorResponse::new(
                    ErrorCode::InvalidRequest,
                    "DSS does not own this entity kind",
                ));
            }
        };
        result.map_err(|error| {
            tracing::error!(error = ?error, %entity_id, ?kind, "unable to purge owned entity");
            ErrorResponse::new(ErrorCode::Internal, "owned entity purge failed")
        })
    }
}

/// Bind and spawn the internal mTLS gRPC server (`Cleanup` + `Search`), returning
/// a future that cancels the listener and waits up to [`DRAIN_TIMEOUT`] for
/// in-flight RPC tasks to finish.
pub(crate) async fn serve(
    state: ApiContext,
    credentials: &InternalRpcCredentials,
    stop: CancellationToken,
) -> anyhow::Result<impl Future<Output = ()>> {
    let config = &state.config;
    let endpoint = if matches!(config.environment, macro_env::Environment::Local) {
        DocumentStorageServiceRpcUrl::new_for_environment(config.environment)?
    } else {
        DocumentStorageServiceRpcUrl::default_for_environment(config.environment)
    };
    let port = endpoint
        .parse_url()
        .context("invalid DSS RPC endpoint URL")?
        .port()
        .context("DSS RPC endpoint must specify a port")?;
    let tls = macro_rpc::tls::server_config(
        &credentials.ca_bundle_pem,
        &credentials.certificate_pem,
        &credentials.private_key_pem,
    )
    .context("DSS RPC TLS configuration is invalid")?;
    let tasks = TaskTracker::new();
    let settings = ServerSettings {
        max_connection_age: Some(MAX_CONNECTION_AGE),
        max_connection_age_grace: MAX_CONNECTION_AGE_GRACE,
        ..Default::default()
    };
    let dss_search = Arc::new(search::DssSearch::from_api_context(&state));
    let server = document_storage_rpc::server::add_services(
        ServerBuilder::new(settings),
        Arc::new(DssCleanup {
            state,
            tasks: tasks.clone(),
        }),
        dss_search,
    )
    .build()
    .await
    .context("failed to build DSS RPC server")?;
    let listener = TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], port)))
        .await
        .context("failed to bind DSS RPC listener")?;
    let bound_port = listener.local_addr()?.port();
    tracing::info!(port = bound_port, "DSS internal gRPC API listening");

    tasks.spawn(server.serve_tls(listener, Arc::new(tls), tasks.clone(), stop.clone()));
    tasks.close();
    Ok(async move {
        stop.cancel();
        if tokio::time::timeout(DRAIN_TIMEOUT, tasks.wait())
            .await
            .is_err()
        {
            tracing::warn!(
                timeout_seconds = DRAIN_TIMEOUT.as_secs(),
                "DSS internal gRPC drain timed out"
            );
        }
    })
}

struct DssCleanup {
    state: ApiContext,
    tasks: TaskTracker,
}

impl DssCleanup {
    // Keep mutations running to completion if the client disconnects mid-flight.
    async fn run<T: Send + 'static>(
        &self,
        operation: impl Future<Output = Result<T, ErrorResponse>> + Send + 'static,
    ) -> Result<T, ErrorResponse> {
        self.tasks
            .spawn(operation.in_current_span())
            .await
            .map_err(|error| {
                tracing::error!(?error, "DSS cleanup task panicked");
                ErrorResponse::new(ErrorCode::Internal, "cleanup task failed")
            })?
    }
}

impl Cleanup for DssCleanup {
    type Error = ErrorResponse;

    #[tracing::instrument(skip_all)]
    async fn delete_user_items(&self, user: &MacroUserIdStr<'_>) -> Result<(), Self::Error> {
        let user = user.clone().into_owned();
        let db = self.state.db.clone();
        let sqs = self.state.sqs_client.clone();
        self.run(async move {
            tracing::info!("deleting user dss items");
            let mut transaction = db.begin().await.map_err(|error| {
                tracing::error!(?error, "failed to begin transaction");
                ErrorResponse::new(ErrorCode::Internal, "user item deletion failed")
            })?;

            let document_ids =
                macro_db_client::user::delete_user_dss_items::delete_documents::delete_user_documents(
                    &mut transaction,
                    user.as_ref(),
                )
                .await
                .map_err(|error| {
                    tracing::error!(?error, "failed to delete user documents");
                    ErrorResponse::new(ErrorCode::Internal, "user item deletion failed")
                })?;

            macro_db_client::user::delete_user_dss_items::delete_chats::delete_user_chats(
                &mut transaction,
                user.as_ref(),
            )
            .await
            .map_err(|error| {
                tracing::error!(?error, "failed to delete user chats");
                ErrorResponse::new(ErrorCode::Internal, "user item deletion failed")
            })?;

            macro_db_client::user::delete_user_dss_items::delete_projects::delete_user_projects(
                &mut transaction,
                user.as_ref(),
            )
            .await
            .map_err(|error| {
                tracing::error!(?error, "failed to delete user projects");
                ErrorResponse::new(ErrorCode::Internal, "user item deletion failed")
            })?;

            transaction.commit().await.map_err(|error| {
                tracing::error!(?error, "failed to commit transaction");
                ErrorResponse::new(ErrorCode::Internal, "user item deletion failed")
            })?;

            let document_ids_with_owner: Vec<(String, String)> = document_ids
                .into_iter()
                .map(|id| (id, user.as_ref().to_string()))
                .collect();

            if let Err(error) = sqs
                .bulk_enqueue_document_delete_with_owner(document_ids_with_owner)
                .await
            {
                tracing::error!(?error, "failed to enqueue document delete");
            }

            Ok(())
        })
        .await
    }

    #[tracing::instrument(skip_all, fields(entity_id = %request.entity_id, entity_kind = ?request.kind, owner.kind = ?request.owner.owner_type()))]
    async fn purge_owned_entity(&self, request: OwnedEntityPurge) -> Result<(), Self::Error> {
        let purge = self.state.owned_purge_state.clone();
        self.run(async move {
            match purge
                .purge(request.kind, request.entity_id, &request.owner)
                .await?
            {
                OwnedPurgeOutcome::Purged => Ok(()),
                OwnedPurgeOutcome::OwnedElsewhere => Err(ErrorResponse::new(
                    ErrorCode::OwnedElsewhere,
                    "entity belongs to another owner",
                )),
            }
        })
        .await
    }

    #[tracing::instrument(skip_all, name = "passwords.team.purge.internal", fields(team_id = %team_id))]
    async fn delete_team_passwords(&self, team_id: Uuid) -> Result<(), Self::Error> {
        let vaults = self.state.passwords_state.service.clone();
        self.run(async move {
            vaults.purge_team(TeamId(team_id)).await.map_err(|error| {
                let code = match error {
                    VaultError::Busy
                    | VaultError::Conflict
                    | VaultError::FolderMissing
                    | VaultError::NotProvisioned
                    | VaultError::SettingUp
                    | VaultError::SetupFailed
                    | VaultError::NeedsRecovery => ErrorCode::VaultBusy,
                    VaultError::Unavailable => ErrorCode::VaultUnavailable,
                    _ => ErrorCode::Internal,
                };
                tracing::warn!(%error, %team_id, "team vault purge failed");
                ErrorResponse::new(code, "team vault purge failed")
            })
        })
        .await
    }

    #[tracing::instrument(skip_all)]
    async fn initialize_starter_docs(
        &self,
        acting_user: &MacroUserIdStr<'_>,
        id_seed: Uuid,
    ) -> Result<Option<StarterGuide>, Self::Error> {
        let user = acting_user.clone().into_owned();
        let state = self.state.clone();
        self.run(async move {
            let id = starter_docs::initialize_for_user(&state, &user, id_seed)
                .await
                .map_err(|_| {
                    ErrorResponse::new(
                        ErrorCode::Internal,
                        "starter document initialization incomplete",
                    )
                })?;
            Ok(Some(StarterGuide {
                document_id: id,
                document_name: starter_docs::HOW_TO_GUIDE_NAME.to_owned(),
            }))
        })
        .await
    }
}
