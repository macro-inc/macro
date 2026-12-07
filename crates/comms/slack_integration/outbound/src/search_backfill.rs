//! Search processing backfill adapter for the importer's durable search outbox.

use search_processing_rpc::client::BackfillRpcError;
use search_processing_rpc::{
    BackfillError, BackfillStatus, Backfills, ChannelBackfill, DeletionFilter,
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

impl<R: Backfills<Error = BackfillRpcError>> RpcSearchBackfill<R> {
    /// Wrap the configured search processing client.
    pub fn new(client: R) -> Self {
        Self(client)
    }
}

impl<R: Backfills<Error = BackfillRpcError>> SearchBackfillClient for RpcSearchBackfill<R> {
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
            .map_err(|_| ImportError::Retryable)?;
        Ok(job.into_uuid())
    }

    async fn progress(&self, receipt: Uuid) -> PortResult<SearchState> {
        let job = receipt.try_into().map_err(|_| ImportError::Retryable)?;
        match self.0.get_backfill_status(job).await {
            Ok(BackfillStatus::Running) => Ok(SearchState::Submitted {
                receipt_id: receipt,
            }),
            Ok(BackfillStatus::Completed) => Ok(SearchState::Completed),
            Ok(BackfillStatus::Failed | BackfillStatus::Cancelled) => Ok(SearchState::Failed),
            // An expired or missing registry entry can be submitted again.
            Err(error) if error.code() == Some(BackfillError::JobNotFound) => {
                Ok(SearchState::Failed)
            }
            Ok(BackfillStatus::Stopped) | Err(_) => Err(ImportError::Retryable.into()),
        }
    }
}
