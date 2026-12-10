//! Search processing backfill adapter for the importer's durable search outbox.

use search_processing_rpc::client::BackfillRpcError;
use search_processing_rpc::{
    Backfill, BackfillError, BackfillStatus, ChannelBackfill, DeletionFilter,
};
use uuid::Uuid;

use slack_integration_core::{
    models::{ImportError, SearchBackfill, SearchState},
    ports::{PortResult, SearchBackfillClient},
};

#[cfg(test)]
mod test;

/// Scoped gRPC implementation of the importer's backfill port.
#[derive(Clone)]
pub struct RpcSearchBackfill<R>(R);

impl<R: Backfill<Error = BackfillRpcError>> RpcSearchBackfill<R> {
    /// Wrap the configured search processing RPC client.
    pub fn new(client: R) -> Self {
        Self(client)
    }
}

impl<R: Backfill<Error = BackfillRpcError>> SearchBackfillClient for RpcSearchBackfill<R> {
    async fn submit(&self, request: &SearchBackfill) -> PortResult<Uuid> {
        let channels = request
            .channel_ids
            .clone()
            .try_into()
            .map_err(|_| ImportError::InvalidInput)?;
        let job = self
            .0
            .start_channel_backfill(ChannelBackfill {
                channels,
                deletion_filter: DeletionFilter::Any,
            })
            .await
            .map_err(|error| {
                tracing::warn!(
                    job_id = %Uuid::from(request.job_id),
                    error = %error,
                    "search processing backfill submission RPC failed"
                );
                ImportError::Retryable
            })?;
        Ok(job.into_uuid())
    }

    async fn progress(&self, receipt: Uuid) -> PortResult<SearchState> {
        let job = receipt.try_into().map_err(|_| ImportError::Retryable)?;
        match self.0.get_backfill_job(job).await {
            Ok(BackfillStatus::Running) => Ok(SearchState::Submitted {
                receipt_id: receipt,
            }),
            Ok(BackfillStatus::Completed) => Ok(SearchState::Completed),
            Ok(BackfillStatus::Failed | BackfillStatus::Cancelled) => Ok(SearchState::Failed),
            // An expired or missing registry entry can be submitted again.
            Err(error) if error.code() == Some(BackfillError::JobNotFound) => {
                Ok(SearchState::Failed)
            }
            Ok(BackfillStatus::Stopped) => Err(ImportError::Retryable.into()),
            Err(error) => {
                tracing::warn!(
                    receipt_id = %receipt,
                    error = %error,
                    "search processing backfill status RPC failed"
                );
                Err(ImportError::Retryable.into())
            }
        }
    }
}
