use macro_rpc::convert::{ConversionError, enumeration, invalid};
use macro_rpc::required;

use crate::{BackfillStatus, ChannelBackfill, DeletionFilter, JobId, generated as proto};

impl From<ChannelBackfill> for proto::StartChannelBackfillRequest {
    fn from(request: ChannelBackfill) -> Self {
        let deletion_filter = match request.deletion_filter {
            DeletionFilter::Any => proto::DeletionFilter::Any,
            DeletionFilter::Active => proto::DeletionFilter::Active,
            DeletionFilter::Deleted => proto::DeletionFilter::Deleted,
        };
        Self {
            channel_ids: request
                .channels
                .into_ids()
                .into_iter()
                .map(|id| id.to_string())
                .collect(),
            deletion_filter: deletion_filter.into(),
        }
    }
}

impl TryFrom<proto::StartChannelBackfillRequest> for ChannelBackfill {
    type Error = ConversionError;

    fn try_from(request: proto::StartChannelBackfillRequest) -> Result<Self, Self::Error> {
        let ids = request
            .channel_ids
            .into_iter()
            .map(|id| id.parse().map_err(|error| invalid("channel_ids", error)))
            .collect::<Result<Vec<_>, _>>()?;
        let channels = ids
            .try_into()
            .map_err(|error| invalid("channel_ids", error))?;
        let deletion_filter =
            enumeration(
                request.deletion_filter,
                "deletion_filter",
                |value| match value {
                    proto::DeletionFilter::Unspecified => None,
                    proto::DeletionFilter::Any => Some(DeletionFilter::Any),
                    proto::DeletionFilter::Active => Some(DeletionFilter::Active),
                    proto::DeletionFilter::Deleted => Some(DeletionFilter::Deleted),
                },
            )?;
        Ok(Self {
            channels,
            deletion_filter,
        })
    }
}

impl From<JobId> for proto::GetBackfillStatusRequest {
    fn from(job: JobId) -> Self {
        Self {
            job_id: Some(job.into_uuid().to_string()),
        }
    }
}

impl TryFrom<proto::GetBackfillStatusRequest> for JobId {
    type Error = ConversionError;

    fn try_from(request: proto::GetBackfillStatusRequest) -> Result<Self, Self::Error> {
        parse_job_id(&required!(request.job_id)?)
    }
}

impl From<JobId> for proto::StartChannelBackfillResponse {
    fn from(job: JobId) -> Self {
        Self {
            job_id: Some(job.into_uuid().to_string()),
        }
    }
}

impl TryFrom<proto::StartChannelBackfillResponse> for JobId {
    type Error = ConversionError;

    fn try_from(response: proto::StartChannelBackfillResponse) -> Result<Self, Self::Error> {
        parse_job_id(&required!(response.job_id)?)
    }
}

fn parse_job_id(id: &str) -> Result<JobId, ConversionError> {
    let uuid: uuid::Uuid = id.parse().map_err(|error| invalid("job_id", error))?;
    uuid.try_into().map_err(|error| invalid("job_id", error))
}

impl From<(JobId, BackfillStatus)> for proto::GetBackfillStatusResponse {
    fn from((job, status): (JobId, BackfillStatus)) -> Self {
        let status = match status {
            BackfillStatus::Running => proto::BackfillStatus::Running,
            BackfillStatus::Completed => proto::BackfillStatus::Completed,
            BackfillStatus::Failed => proto::BackfillStatus::Failed,
            BackfillStatus::Cancelled => proto::BackfillStatus::Cancelled,
            BackfillStatus::Stopped => proto::BackfillStatus::Stopped,
        };
        Self {
            job_id: Some(job.into_uuid().to_string()),
            status: status.into(),
        }
    }
}

impl TryFrom<proto::GetBackfillStatusResponse> for (JobId, BackfillStatus) {
    type Error = ConversionError;

    fn try_from(response: proto::GetBackfillStatusResponse) -> Result<Self, Self::Error> {
        let job = parse_job_id(&required!(response.job_id)?)?;
        let status = enumeration(response.status, "status", |value| match value {
            proto::BackfillStatus::Unspecified => None,
            proto::BackfillStatus::Running => Some(BackfillStatus::Running),
            proto::BackfillStatus::Completed => Some(BackfillStatus::Completed),
            proto::BackfillStatus::Failed => Some(BackfillStatus::Failed),
            proto::BackfillStatus::Cancelled => Some(BackfillStatus::Cancelled),
            proto::BackfillStatus::Stopped => Some(BackfillStatus::Stopped),
        })?;
        Ok((job, status))
    }
}
