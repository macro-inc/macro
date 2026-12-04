//! Ports of the issue reports.

use uuid::Uuid;

use super::models::{Filed, Filing};

/// Storage of reports: which thread each joined, and the rate limits.
pub trait IssueReportRepo: Send + Sync + 'static {
    /// The storage error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// File `report`: into its problem's open thread (opened within
    /// `DEDUPE_WINDOW` of its time), else a new thread unless a rate limit
    /// is reached. A report filed before changes nothing. One problem's
    /// reports are filed one at a time.
    fn file(&self, report: &Filed) -> impl Future<Output = Result<Filing, Self::Err>> + Send;

    /// Note that the thread's root message was posted.
    fn mark_posted(&self, thread: Uuid) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// The engineers' channel, where reports are posted.
pub trait ReportChannel: Send + Sync + 'static {
    /// Post `markdown` as the message `id`, as a reply in `thread` when
    /// given. Posting an id again posts nothing new.
    fn post(
        &self,
        id: Uuid,
        thread: Option<Uuid>,
        markdown: String,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;
}
