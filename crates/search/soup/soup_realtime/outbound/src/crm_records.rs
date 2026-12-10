//! Carry a CRM record's field edits to the people who can see it.

#[cfg(test)]
mod test;

use std::sync::Arc;

use crm_core::record_changes::{ChangedRecord, RecordChanges};
use entity_kind::EntityType;
use soup_realtime_core::models::{Patch, SoupRealtimePatch};
use soup_realtime_core::ports::SoupRealtimeService;
use tokio_util::task::TaskTracker;
use tracing::Instrument as _;

/// Tells a CRM record's current viewers that it changed, as a Soup patch on
/// the record: the patch reaches only those the record's audience names now,
/// and each one's subscription reads the row as them before sending it. Their
/// open lists and records take the new fields from that row.
///
/// Patches go out on tasks tracked by `tasks`, so a write never waits for
/// them and shutdown drains them.
pub struct SoupCrmRecordChanges<S> {
    soup: Arc<S>,
    tasks: TaskTracker,
}

impl<S> SoupCrmRecordChanges<S> {
    /// Publish through `soup` on tasks tracked by `tasks`.
    pub fn new(soup: Arc<S>, tasks: TaskTracker) -> Self {
        Self { soup, tasks }
    }
}

impl<S> std::fmt::Debug for SoupCrmRecordChanges<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoupCrmRecordChanges")
            .finish_non_exhaustive()
    }
}

impl<S: SoupRealtimeService> RecordChanges for SoupCrmRecordChanges<S> {
    fn record_changed(&self, record: ChangedRecord) {
        let (entity_type, record_id) = match record {
            ChangedRecord::Company(id) => (EntityType::CrmCompany, id),
            ChangedRecord::Contact(id) => (EntityType::CrmContact, id),
        };
        let span = tracing::info_span!(
            "crm.record_changed.soup_patch",
            crm.record_type = %entity_type,
            crm.record_id = %record_id,
            publish_count = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        let soup = Arc::clone(&self.soup);
        self.tasks.spawn(
            async move {
                let patch = SoupRealtimePatch::for_entity(Patch::Updated(
                    entity_type.with_entity_string(record_id.to_string()),
                ));
                let span = tracing::Span::current();
                match soup.notify_users(vec![patch]).await {
                    Ok(delivery) => {
                        span.record("publish_count", delivery.publish_count);
                        span.record("outcome", "published");
                    }
                    Err(error) => {
                        tracing::warn!(error = ?error, "failed to tell a CRM record's viewers it changed");
                        span.record("outcome", "failed");
                    }
                }
            }
            .instrument(span),
        );
    }
}
