//! gRPC composition and adapter for DSS account and team lifecycle operations.

use std::{future::Future, net::SocketAddr, sync::Arc, time::Duration};

use anyhow::Context;
use document_storage_rpc::{
    Cleanup, ErrorCode, ErrorResponse, OwnedEntityKind, OwnedEntityPurge, StarterGuide,
};
use entity_registry_core::{OwnedPurgeOutcome, RegisteredEntityType};
use macro_rpc::server::{ServerBuilder, ServerSettings};
use macro_rpc::tls::InternalRpcCredentials;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use passwords_core::models::{Error as VaultError, TeamId};
use service_urls::DocumentStorageServiceRpcUrl;
use tokio::net::TcpListener;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::Instrument;
use uuid::Uuid;

use crate::{
    api::context::ApiContext,
    service::{delete_user_items, owned_purge::PurgeError, starter_docs},
};

const MAX_CONNECTION_AGE: Duration = Duration::from_secs(300);
const DRAIN_TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) async fn serve(
    state: ApiContext,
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
    let credentials =
        InternalRpcCredentials::load().context("could not load DSS RPC credentials")?;
    let expiry = macro_rpc::tls::report_certificate_expiry(&credentials.certificate_pem)
        .context("DSS RPC certificate is not readable")?;
    let tls = macro_rpc::tls::server_config(
        &credentials.ca_bundle_pem,
        &credentials.certificate_pem,
        &credentials.private_key_pem,
    )
    .context("DSS RPC TLS configuration is invalid")?;
    let tasks = TaskTracker::new();
    let settings = ServerSettings {
        max_connection_age: Some(MAX_CONNECTION_AGE),
        ..Default::default()
    };
    let server = document_storage_rpc::server::add_service(
        ServerBuilder::new(settings),
        Arc::new(DssCleanup {
            state,
            tasks: tasks.clone(),
        }),
    )
    .build()
    .await
    .context("failed to build DSS RPC server")?;
    let listener = TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], port)))
        .await
        .context("failed to bind DSS RPC listener")?;
    let bound_port = listener.local_addr()?.port();
    tracing::info!(port = bound_port, "DSS RPC API listening");

    tasks.spawn(server.serve_tls(listener, Arc::new(tls), tasks.clone(), stop.clone()));
    tasks.close();
    Ok(async move {
        let _expiry = expiry;
        stop.cancel();
        if tokio::time::timeout(DRAIN_TIMEOUT, tasks.wait())
            .await
            .is_err()
        {
            tracing::warn!("DSS RPC drain timed out");
        }
    })
}

struct DssCleanup {
    state: ApiContext,
    tasks: TaskTracker,
}

impl DssCleanup {
    // Like the REST mutation middleware, keep running if the client disconnects.
    async fn run<T: Send + 'static>(
        &self,
        operation: impl Future<Output = Result<T, ErrorResponse>> + Send + 'static,
    ) -> Result<T, ErrorResponse> {
        self.tasks
            .spawn(operation.in_current_span())
            .await
            .map_err(|error| {
                tracing::error!(?error, "DSS cleanup task failed");
                ErrorResponse {
                    code: ErrorCode::Internal,
                    message: "cleanup task failed",
                }
            })?
    }
}

impl Cleanup for DssCleanup {
    type Error = ErrorResponse;

    async fn delete_user_items(&self, user: &MacroUserIdStr<'_>) -> Result<(), Self::Error> {
        let user = user.clone().into_owned();
        let db = self.state.db.clone();
        let sqs = self.state.sqs_client.clone();
        self.run(async move {
            delete_user_items::delete_user_items(&db, &sqs, user.as_ref())
                .await
                .map_err(|_| ErrorResponse {
                    code: ErrorCode::Internal,
                    message: "user item deletion failed",
                })
        })
        .await
    }

    #[tracing::instrument(skip_all, fields(entity_id = %request.entity_id, entity_kind = ?request.kind))]
    async fn purge_owned_entity(&self, request: OwnedEntityPurge) -> Result<(), Self::Error> {
        let purge = self.state.owned_purge_state.clone();
        let kind = match request.kind {
            OwnedEntityKind::Document => RegisteredEntityType::Document,
            OwnedEntityKind::Chat => RegisteredEntityType::Chat,
            OwnedEntityKind::Project => RegisteredEntityType::Project,
        };
        self.run(async move {
            match purge.purge(kind, request.entity_id, &request.owner).await {
                Ok(OwnedPurgeOutcome::Purged) => Ok(()),
                Ok(OwnedPurgeOutcome::OwnedElsewhere) => Err(ErrorResponse {
                    code: ErrorCode::OwnedElsewhere,
                    message: "entity belongs to another owner",
                }),
                Err(PurgeError::Unsupported) => Err(ErrorResponse {
                    code: ErrorCode::InvalidRequest,
                    message: "DSS does not own this entity kind",
                }),
                Err(PurgeError::Failed) => Err(ErrorResponse {
                    code: ErrorCode::Internal,
                    message: "owned entity purge failed",
                }),
            }
        })
        .await
    }

    async fn purge_team_vault(&self, team_id: Uuid) -> Result<(), Self::Error> {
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
                ErrorResponse {
                    code,
                    message: "team vault purge failed",
                }
            })
        })
        .await
    }

    async fn initialize_starter_docs(
        &self,
        acting_user: &MacroUserIdStr<'_>,
    ) -> Result<Option<StarterGuide>, Self::Error> {
        let user = acting_user.clone().into_owned();
        let state = self.state.clone();
        self.run(async move {
            let id = starter_docs::initialize_for_user(&state, &user)
                .await
                .map_err(|_| ErrorResponse {
                    code: ErrorCode::Internal,
                    message: "starter document initialization incomplete",
                })?;
            Ok(Some(StarterGuide {
                document_id: id,
                document_name: starter_docs::HOW_TO_GUIDE_NAME.to_owned(),
            }))
        })
        .await
    }
}
