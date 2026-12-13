//! The Postgres reader behind `email_thread_summary_core`'s port.
#![deny(missing_docs)]

mod summary;

use email_thread_summary_core::{ThreadSummaryError, ThreadSummaryReader};
use email_types::service::message::ThreadHistoryInfo;
use futures::FutureExt;
use futures::future::BoxFuture;
use sqlx::PgPool;
use std::collections::HashMap;
use uuid::Uuid;

/// Reads thread summaries from the message and thread tables.
#[derive(Clone, Debug)]
pub struct PgThreadSummaries {
    pool: PgPool,
}

impl PgThreadSummaries {
    /// A reader over `pool`, which may be a read replica.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl ThreadSummaryReader for PgThreadSummaries {
    type Err = ThreadSummaryError;

    fn thread_summaries<'a>(
        &'a self,
        link_ids: &'a [Uuid],
        thread_ids: &'a [Uuid],
    ) -> BoxFuture<'a, Result<HashMap<Uuid, ThreadHistoryInfo>, Self::Err>> {
        summary::get_thread_summary_info(&self.pool, link_ids, thread_ids)
            .map(|result| {
                result.map_err(|error| {
                    ThreadSummaryError::Internal(rootcause::Report::new(error).into_dynamic())
                })
            })
            .boxed()
    }
}
