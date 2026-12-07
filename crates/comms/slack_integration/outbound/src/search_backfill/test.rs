use std::{collections::VecDeque, sync::Mutex};

use chrono::Utc;
use search_processing_rpc::JobId;

use super::*;

const CHANNEL: Uuid = Uuid::from_u128(1);
const RECEIPT: Uuid = Uuid::from_u128(2);

struct TestBackfills(Mutex<VecDeque<Result<BackfillStatus, BackfillRpcError>>>);

impl Backfills for TestBackfills {
    type Error = BackfillRpcError;

    async fn start_channel_backfill(&self, request: ChannelBackfill) -> Result<JobId, Self::Error> {
        assert_eq!(request.channels.into_ids(), [CHANNEL]);
        assert_eq!(request.deletion_filter, DeletionFilter::Any);
        Ok(RECEIPT.try_into().unwrap())
    }

    async fn get_backfill_status(&self, job: JobId) -> Result<BackfillStatus, Self::Error> {
        assert_eq!(job.into_uuid(), RECEIPT);
        self.0.lock().unwrap().pop_front().unwrap()
    }
}

#[tokio::test]
async fn submits_exact_scope_and_polls_actual_receipt_until_publication() {
    let client = RpcSearchBackfill::new(TestBackfills(Mutex::new(VecDeque::from([
        Ok(BackfillStatus::Running),
        Ok(BackfillStatus::Completed),
    ]))));
    let scope = SearchBackfill {
        job_id: Uuid::now_v7().try_into().unwrap(),
        channel_ids: vec![CHANNEL],
        generation: 4,
        state: SearchState::Pending,
        updated_at: Utc::now(),
    };
    assert_eq!(client.submit(&scope).await.unwrap(), RECEIPT);
    assert_eq!(
        client.progress(RECEIPT).await.unwrap(),
        SearchState::Submitted {
            receipt_id: RECEIPT
        }
    );
    assert_eq!(
        client.progress(RECEIPT).await.unwrap(),
        SearchState::Completed
    );
}

#[tokio::test]
async fn missing_failed_and_cancelled_receipts_can_be_resubmitted() {
    let client = RpcSearchBackfill::new(TestBackfills(Mutex::new(VecDeque::from([
        Err(BackfillRpcError::Service {
            code: BackfillError::JobNotFound,
            message: String::new(),
        }),
        Ok(BackfillStatus::Failed),
        Ok(BackfillStatus::Cancelled),
    ]))));
    for _ in 0..3 {
        assert_eq!(client.progress(RECEIPT).await.unwrap(), SearchState::Failed);
    }
}

#[tokio::test]
async fn transport_failure_or_stopped_job_does_not_complete_the_import() {
    let client = RpcSearchBackfill::new(TestBackfills(Mutex::new(VecDeque::from([
        Err(BackfillRpcError::DeadlineExceeded),
        Ok(BackfillStatus::Stopped),
    ]))));
    for _ in 0..2 {
        assert_eq!(
            client
                .progress(RECEIPT)
                .await
                .unwrap_err()
                .into_current_context(),
            ImportError::Retryable,
        );
    }
}

#[tokio::test]
async fn empty_scope_is_never_a_global_backfill() {
    let client = RpcSearchBackfill::new(TestBackfills(Mutex::default()));
    let scope = SearchBackfill {
        job_id: Uuid::now_v7().try_into().unwrap(),
        channel_ids: vec![],
        generation: 4,
        state: SearchState::Pending,
        updated_at: Utc::now(),
    };
    assert_eq!(
        client
            .submit(&scope)
            .await
            .unwrap_err()
            .into_current_context(),
        ImportError::InvalidInput,
    );
}
