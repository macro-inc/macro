//! Server adapter for the account and team cleanup API.

use std::sync::Arc;

use macro_rpc::convert::ConversionError;
use macro_rpc::error::{error_status, invalid_argument};
use macro_rpc::required;
use macro_rpc::server::{PeerIdentity, ServerBuilder};
use tonic::{Request, Response, Status};

use crate::errors::DssErrors;
use crate::proto::cleanup_server::CleanupServer;
use crate::{Cleanup, ErrorResponse, convert, proto};

pub(crate) const MAX_MESSAGE_BYTES: usize = 1024 * 1024;

/// Register the typed implementation with the server and reflection.
pub fn add_service<T: Cleanup<Error = ErrorResponse>>(
    server: ServerBuilder,
    cleanup: Arc<T>,
) -> ServerBuilder {
    let mut service = CleanupServer::new(Adapter(cleanup))
        .max_decoding_message_size(MAX_MESSAGE_BYTES)
        .max_encoding_message_size(MAX_MESSAGE_BYTES)
        .send_compressed(macro_rpc::COMPRESSION[0]);
    for encoding in macro_rpc::COMPRESSION {
        service = service.accept_compressed(encoding);
    }
    server
        .add_service(service)
        .descriptor_set(proto::DESCRIPTORS)
}

#[derive(Clone, Copy)]
enum CallerService {
    AuthenticationService,
}

impl CallerService {
    fn from_identity(identity: &str) -> Option<Self> {
        let (environment, service) = identity
            .strip_prefix("spiffe://macro.com/")?
            .split_once('/')?;
        // Each environment's CA limits which leaves can connect.
        if !matches!(environment, "local" | "dev" | "prd") {
            return None;
        }
        match service {
            "authentication-service" => Some(Self::AuthenticationService),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Rpc {
    DeleteUserItems,
    PurgeOwnedEntity,
    PurgeTeamVault,
    InitializeStarterDocs,
}

impl Rpc {
    fn allows(self, caller: CallerService) -> bool {
        match self {
            Self::DeleteUserItems
            | Self::PurgeOwnedEntity
            | Self::PurgeTeamVault
            | Self::InitializeStarterDocs => matches!(caller, CallerService::AuthenticationService),
        }
    }
}

/// Only the authentication service may select the user for account lifecycle
/// operations or choose the entity and owner for team lifecycle operations.
fn authorize<T>(request: &Request<T>, rpc: Rpc) -> Result<(), Status> {
    let peer_san = PeerIdentity::of(request).map(PeerIdentity::as_str);
    let caller = peer_san.and_then(CallerService::from_identity);
    if caller.is_some_and(|caller| rpc.allows(caller)) {
        return Ok(());
    }
    tracing::warn!(?rpc, ?peer_san, "DSS RPC caller denied");
    Err(Status::permission_denied(
        "caller cannot perform this DSS operation",
    ))
}

fn malformed(error: ConversionError) -> Status {
    invalid_argument::<DssErrors>(&error)
}

fn failure(error: ErrorResponse) -> Status {
    error_status::<DssErrors>(error.code, error.message)
}

struct Adapter<T>(Arc<T>);

#[tonic::async_trait]
impl<T: Cleanup<Error = ErrorResponse>> proto::cleanup_server::Cleanup for Adapter<T> {
    async fn delete_user_items(
        &self,
        req: Request<proto::DeleteUserItemsRequest>,
    ) -> Result<Response<proto::Empty>, Status> {
        authorize(&req, Rpc::DeleteUserItems)?;
        let req = req.into_inner();
        let user = required!(req.user)
            .and_then(convert::macro_user)
            .map_err(malformed)?;
        self.0.delete_user_items(&user).await.map_err(failure)?;
        Ok(Response::new(proto::Empty {}))
    }

    async fn purge_owned_entity(
        &self,
        req: Request<proto::PurgeOwnedEntityRequest>,
    ) -> Result<Response<proto::Empty>, Status> {
        authorize(&req, Rpc::PurgeOwnedEntity)?;
        let input = req.into_inner().try_into().map_err(malformed)?;
        self.0.purge_owned_entity(input).await.map_err(failure)?;
        Ok(Response::new(proto::Empty {}))
    }

    async fn purge_team_vault(
        &self,
        req: Request<proto::PurgeTeamVaultRequest>,
    ) -> Result<Response<proto::Empty>, Status> {
        authorize(&req, Rpc::PurgeTeamVault)?;
        let team_id = convert::uuid(&req.into_inner().team_id, "team_id").map_err(malformed)?;
        self.0.purge_team_vault(team_id).await.map_err(failure)?;
        Ok(Response::new(proto::Empty {}))
    }

    async fn initialize_starter_docs(
        &self,
        req: Request<proto::InitializeStarterDocsRequest>,
    ) -> Result<Response<proto::InitializeStarterDocsResponse>, Status> {
        authorize(&req, Rpc::InitializeStarterDocs)?;
        let req = req.into_inner();
        let user = required!(req.acting_user)
            .and_then(convert::macro_user)
            .map_err(malformed)?;
        let guide = self
            .0
            .initialize_starter_docs(&user)
            .await
            .map_err(failure)?;
        Ok(Response::new(proto::InitializeStarterDocsResponse {
            guide: guide.map(Into::into),
        }))
    }
}
