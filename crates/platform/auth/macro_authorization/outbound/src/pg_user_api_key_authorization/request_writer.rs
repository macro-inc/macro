//! Writes account manager requests to `account_manager_requests` off the
//! request path: the request's task only puts the record on a bounded
//! channel, and one writer task per repository inserts what has queued up in
//! batches. When the writer falls behind, new records are dropped and logged
//! rather than slowing the requests down.

use std::sync::{Arc, OnceLock};

use macro_authorization_core::models::AccountManagerRequest;
use sqlx::PgPool;
use tokio::sync::mpsc;
use tracing::Instrument as _;

/// Records the channel holds before new ones are dropped.
const QUEUE: usize = 4096;
/// Most rows one insert writes.
const BATCH: usize = 500;

/// Hands manager requests to a writer task, started on first use so a
/// repository built outside a runtime (or never given a manager request)
/// spawns nothing.
#[derive(Clone, Debug)]
pub(super) struct RequestWriter {
    pool: PgPool,
    sender: Arc<OnceLock<Option<mpsc::Sender<AccountManagerRequest>>>>,
}

impl RequestWriter {
    pub(super) fn new(pool: PgPool) -> Self {
        Self {
            pool,
            sender: Arc::default(),
        }
    }

    /// Queue `request` without waiting.
    pub(super) fn record(&self, request: AccountManagerRequest) {
        let sender = self.sender.get_or_init(|| {
            let runtime = tokio::runtime::Handle::try_current().ok()?;
            let (sender, receiver) = mpsc::channel(QUEUE);
            runtime.spawn(write(self.pool.clone(), receiver));
            Some(sender)
        });
        let Some(sender) = sender else {
            tracing::warn!(
                grant_id = %request.grant_id,
                "no runtime to write account manager requests; dropped one"
            );
            return;
        };
        if let Err(error) = sender.try_send(request) {
            let (reason, request) = match error {
                mpsc::error::TrySendError::Full(request) => ("full", request),
                mpsc::error::TrySendError::Closed(request) => ("closed", request),
            };
            tracing::warn!(
                grant_id = %request.grant_id,
                reason,
                "account manager request queue {reason}; dropped one"
            );
        }
    }
}

/// The writer task: waits for a record, takes whatever else has queued up to
/// a batch, inserts it, and repeats until every sender is gone.
async fn write(pool: PgPool, mut receiver: mpsc::Receiver<AccountManagerRequest>) {
    let mut batch = Vec::with_capacity(BATCH);
    while receiver.recv_many(&mut batch, BATCH).await > 0 {
        let span = tracing::info_span!(
            "account_manager.record_requests",
            count = batch.len(),
            otel.status_code = tracing::field::Empty,
        );
        if let Err(error) = insert(&pool, &batch).instrument(span.clone()).await {
            span.record("otel.status_code", "ERROR");
            tracing::warn!(
                parent: &span,
                error = ?error,
                count = batch.len(),
                "could not record account manager requests"
            );
        }
        batch.clear();
    }
}

pub(super) async fn insert(
    pool: &PgPool,
    batch: &[AccountManagerRequest],
) -> Result<(), sqlx::Error> {
    let grant_ids: Vec<_> = batch.iter().map(|request| request.grant_id).collect();
    let methods: Vec<_> = batch.iter().map(|request| request.method.clone()).collect();
    let routes: Vec<_> = batch.iter().map(|request| request.route.clone()).collect();
    let statuses: Vec<_> = batch
        .iter()
        .map(|request| {
            request
                .status_code
                .and_then(|code| i16::try_from(code).ok())
        })
        .collect();
    let times: Vec<_> = batch.iter().map(|request| request.occurred_at).collect();
    sqlx::query!(
        r#"
        INSERT INTO account_manager_requests (grant_id, method, route, status_code, occurred_at)
        SELECT * FROM UNNEST($1::uuid[], $2::text[], $3::text[], $4::int2[], $5::timestamptz[])
        "#,
        &grant_ids,
        &methods,
        &routes as &[Option<String>],
        &statuses as &[Option<i16>],
        &times,
    )
    .execute(pool)
    .await?;

    Ok(())
}
