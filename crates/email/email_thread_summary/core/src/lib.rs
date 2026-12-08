//! What an email thread looks like in a list: its first and last message
//! times, when its owner last viewed it, its subject, snippet and sender.
#![deny(missing_docs)]

use email_types::service::message::ThreadHistoryInfo;
use futures::future::BoxFuture;
use std::collections::HashMap;
use uuid::Uuid;

/// Why a thread summary read failed.
#[derive(Debug, thiserror::Error)]
pub enum ThreadSummaryError {
    /// The store could not be read.
    #[error("Failed to fetch thread summary info: {0}")]
    Internal(rootcause::Report),
}

/// Reads thread summaries for readers outside the email service, such as
/// search. Those readers hold it as a trait object, so it boxes its future.
pub trait ThreadSummaryReader: Send + Sync + 'static {
    /// Why a read failed.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The summary of each of `thread_ids` that lives in one of `link_ids`,
    /// keyed by thread id. A thread whose latest message is in the trash, or
    /// that has only messages missing at the provider, has no summary.
    fn thread_summaries<'a>(
        &'a self,
        link_ids: &'a [Uuid],
        thread_ids: &'a [Uuid],
    ) -> BoxFuture<'a, Result<HashMap<Uuid, ThreadHistoryInfo>, Self::Err>>;
}

#[cfg(test)]
mod test;
