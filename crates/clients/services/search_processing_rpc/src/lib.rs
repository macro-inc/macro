#![deny(missing_docs)]
//! Typed internal search processing APIs for submitting and tracking backfills.

use std::future::Future;

use uuid::Uuid;

pub mod client;
mod convert;
pub mod server;

#[cfg(test)]
mod test;

mod generated {
    tonic::include_proto!("search_processing.v1");

    pub const DESCRIPTORS: &[u8] = include_bytes!(env!("MACRO_RPC_DESCRIPTOR_SET"));
}

const MAX_MESSAGE_BYTES: usize = 64 * 1024;

/// A batch of explicit channels. The constructor prevents a caller from
/// starting an unbounded backfill.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelScope(Vec<Uuid>);

impl TryFrom<Vec<Uuid>> for ChannelScope {
    type Error = InvalidChannelScope;

    fn try_from(ids: Vec<Uuid>) -> Result<Self, Self::Error> {
        if !(1..=50).contains(&ids.len()) || ids.iter().any(|id| id.is_nil() || id.is_max()) {
            return Err(InvalidChannelScope);
        }
        Ok(Self(ids))
    }
}

impl ChannelScope {
    /// The explicitly scoped channel IDs.
    pub fn into_ids(self) -> Vec<Uuid> {
        self.0
    }
}

/// An empty, oversized or malformed channel scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("expected 1 to 50 non-sentinel channel UUIDs")]
pub struct InvalidChannelScope;

/// Which channel messages to publish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeletionFilter {
    /// Include active and deleted messages.
    Any,
    /// Only active messages.
    Active,
    /// Only deleted messages.
    Deleted,
}

/// A channel backfill job to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelBackfill {
    /// Explicit channel scope.
    pub channels: ChannelScope,
    /// Filter applied to the messages in scope.
    pub deletion_filter: DeletionFilter,
}

/// Receipt for a backfill registered by search processing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JobId(Uuid);

impl TryFrom<Uuid> for JobId {
    type Error = InvalidJobId;

    fn try_from(id: Uuid) -> Result<Self, Self::Error> {
        if id.is_nil() || id.is_max() {
            return Err(InvalidJobId);
        }
        Ok(Self(id))
    }
}

impl JobId {
    /// The identifier used by the job registry.
    pub fn into_uuid(self) -> Uuid {
        self.0
    }
}

/// A reserved job ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("expected a non-sentinel job UUID")]
pub struct InvalidJobId;

/// Current state of a registered backfill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackfillStatus {
    /// The job is running.
    Running,
    /// All messages were queued.
    Completed,
    /// The job failed.
    Failed,
    /// The job was cancelled.
    Cancelled,
    /// The search index refused writes and the job stopped.
    Stopped,
}

/// Domain error codes shared by clients and servers.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, strum::Display, strum::IntoStaticStr, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum BackfillError {
    /// The request has invalid fields.
    InvalidRequest,
    /// The job does not exist or has expired.
    JobNotFound,
    /// The job registry could not complete the operation.
    RegistryUnavailable,
}

/// Maps search processing error codes to gRPC statuses.
#[derive(Debug)]
pub struct BackfillErrors;

impl macro_rpc::error::ErrorCodes for BackfillErrors {
    type Code = BackfillError;
    const DOMAIN: &'static str = "search-processing.macro.com";

    fn grpc_code(code: Self::Code) -> tonic::Code {
        match code {
            BackfillError::InvalidRequest => tonic::Code::InvalidArgument,
            BackfillError::JobNotFound => tonic::Code::NotFound,
            BackfillError::RegistryUnavailable => tonic::Code::Internal,
        }
    }

    fn invalid_argument() -> Self::Code {
        BackfillError::InvalidRequest
    }
}

/// Submit and track backfill jobs.
pub trait Backfills: Send + Sync + 'static {
    /// Reason a call failed.
    type Error;

    /// Start a new job and return its receipt. Each successful call starts a job.
    fn start_channel_backfill(
        &self,
        request: ChannelBackfill,
    ) -> impl Future<Output = Result<JobId, Self::Error>> + Send;

    /// Fetch a job's current state.
    fn get_backfill_status(
        &self,
        job: JobId,
    ) -> impl Future<Output = Result<BackfillStatus, Self::Error>> + Send;
}
