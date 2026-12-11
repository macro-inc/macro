//! The server side: [`add_services`] puts the document storage service's
//! [`Cleanup`] and [`Search`] implementations on a `macro_rpc` server.
//!
//! Only a certificate of the internal CA gets a connection; the generated
//! [`AuthorizedCleanup`] and [`AuthorizedSearch`] wrappers enforce
//! [`crate::caller::policy`] before any handler runs and answer a bare
//! `PERMISSION_DENIED` (no domain `ErrorInfo`) otherwise.

use std::sync::Arc;

use macro_rpc::convert::ConversionError;
use macro_rpc::error::{error_status, invalid_argument};
use macro_rpc::server::ServerBuilder;
use tonic::{Request, Response, Status};
use uuid::Uuid;

use crate::caller;
use crate::convert;
use crate::generated as proto;
use crate::generated::{AuthorizedCleanup, AuthorizedSearch};
use crate::{
    CLEANUP_MAX_MESSAGE_BYTES, Cleanup, DssErrors, ErrorResponse, SEARCH_MAX_MESSAGE_BYTES, Search,
};

/// Register both DSS internal gRPC services (`Cleanup` and `Search`) and their
/// reflection descriptors.
pub fn add_services(
    builder: ServerBuilder,
    cleanup: Arc<impl Cleanup<Error = ErrorResponse>>,
    search: Arc<impl Search<Error = ErrorResponse>>,
) -> ServerBuilder {
    let policy = caller::policy();
    builder
        .add_service(
            AuthorizedCleanup::new(Adapter { inner: cleanup }, policy)
                .into_server(CLEANUP_MAX_MESSAGE_BYTES),
        )
        .add_service(
            AuthorizedSearch::new(Adapter { inner: search }, policy)
                .into_server(SEARCH_MAX_MESSAGE_BYTES),
        )
        .descriptor_set(proto::FILE_DESCRIPTOR_SET)
}

struct Adapter<T> {
    inner: Arc<T>,
}

fn malformed(error: ConversionError) -> Status {
    invalid_argument::<DssErrors>(&error)
}

fn status(error: ErrorResponse) -> Status {
    error_status::<DssErrors>(error.code, error.message)
}

#[tonic::async_trait]
impl<T: Cleanup<Error = ErrorResponse>> proto::cleanup_server::Cleanup for Adapter<T> {
    async fn delete_user_items(
        &self,
        request: Request<proto::DeleteUserItemsRequest>,
    ) -> Result<Response<proto::Empty>, Status> {
        let user = convert::macro_user(request.into_inner().user, "user").map_err(malformed)?;
        self.inner.delete_user_items(&user).await.map_err(status)?;
        Ok(Response::new(proto::Empty {}))
    }

    async fn purge_owned_entity(
        &self,
        request: Request<proto::PurgeOwnedEntityRequest>,
    ) -> Result<Response<proto::Empty>, Status> {
        let request = request.into_inner().try_into().map_err(malformed)?;
        self.inner
            .purge_owned_entity(request)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::Empty {}))
    }

    async fn delete_team_passwords(
        &self,
        request: Request<proto::DeleteTeamPasswordsRequest>,
    ) -> Result<Response<proto::Empty>, Status> {
        let team_id = convert::uuid(&request.into_inner().team_id, "team_id").map_err(malformed)?;
        self.inner
            .delete_team_passwords(team_id)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::Empty {}))
    }

    async fn initialize_starter_docs(
        &self,
        request: Request<proto::InitializeStarterDocsRequest>,
    ) -> Result<Response<proto::InitializeStarterDocsResponse>, Status> {
        let request = request.into_inner();
        let user = convert::macro_user(request.acting_user, "acting_user").map_err(malformed)?;
        // A caller from before `id_seed` sends none: a fresh random seed still
        // gives ids nobody can work out, though a retry of that call would
        // seed a second set.
        let id_seed = convert::optional_uuid(request.id_seed, "id_seed")
            .map_err(malformed)?
            .unwrap_or_else(Uuid::new_v4);
        let guide = self
            .inner
            .initialize_starter_docs(&user, id_seed)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::InitializeStarterDocsResponse {
            guide: guide.map(Into::into),
        }))
    }
}

#[tonic::async_trait]
impl<T: Search<Error = ErrorResponse>> proto::search_server::Search for Adapter<T> {
    async fn search_unified(
        &self,
        request: Request<proto::SearchUnifiedRequest>,
    ) -> Result<Response<proto::SearchUnifiedResponse>, Status> {
        let query = request.into_inner().try_into().map_err(malformed)?;
        let response = self.inner.search_unified(query).await.map_err(status)?;
        Ok(Response::new(response.into()))
    }

    async fn search_channel_names(
        &self,
        request: Request<proto::SearchChannelNamesRequest>,
    ) -> Result<Response<proto::SearchChannelNamesResponse>, Status> {
        let query = request.into_inner().try_into().map_err(malformed)?;
        let response = self
            .inner
            .search_channel_names(query)
            .await
            .map_err(status)?;
        Ok(Response::new(response.into()))
    }
}
