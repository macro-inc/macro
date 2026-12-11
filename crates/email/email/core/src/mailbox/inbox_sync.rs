//! Admission, reconciliation and delivery dispositions for Gmail inbox updates.

mod catalog;
mod delete_message;
mod error_policy;
mod gmail_message;
mod import_ports;
mod label_writes;
mod pending_labels;
mod ports;
mod stored_catalog;
#[cfg(test)]
mod test;
mod update_labels;
mod upsert_message;

pub use catalog::{LabelCatalogRepository, ThreadReindexQueue, sync_labels};
pub use error_policy::handle_operation_error;
pub use gmail_message::{ensure_recovery_backfill_job, repair_stale_cursor};
pub use import_ports::*;
pub use pending_labels::{
    MessageResyncRepository, PendingAroundRead, read_around as read_pending_around, resync_snapshot,
};
pub use ports::*;
pub use stored_catalog::CATALOG_REFRESH_EVERY;
pub use upsert_message::contacts::{CrmContactRecipient, crm_contact_requests};
pub use upsert_message::contacts::{build_contact_connections, sent_recipient_contacts};
pub use upsert_message::notifications::build_notification_recipients;
pub use upsert_message::{process_and_insert_message, resync_around, upload_claimed_attachments};

use super::connection::ConnectionSourceError;
use crate::events::EmailMacroEvent;
use crate::message_labels::gmail_ops::GmailOpsLinks;
use anyhow::anyhow;
use delete_message::delete_message;
use email_types::gmail::inbox_sync::{InboxSyncOperation, InboxSyncPubsubMessage};
use email_types::service::link::Link;
use email_types::service::pubsub::{DetailedError, FailureReason, ProcessingError};
use macro_event_broker_core::MacroEventBroker;
use std::result;
use update_labels::update_labels;

/// Final action for a decoded or malformed delivery.
pub enum InboxSyncDisposition {
    /// The operation completed or was intentionally skipped.
    DoneDelete,
    /// Delete best-effort and return this original decoding failure.
    InvalidDelete(anyhow::Error),
    /// Delete the delivery under the existing terminal-error span.
    FailureDelete {
        /// Original decoded operation for the existing span and event fields.
        data: InboxSyncPubsubMessage,
        /// Original classified failure.
        error: DetailedError,
        /// Domain-selected terminal event.
        log: InboxSyncFailureLog,
    },
    /// Retain the delivery for redelivery and return success to the worker loop.
    LeaveForRedelivery {
        /// Original decoded operation for the existing span and event fields.
        data: InboxSyncPubsubMessage,
        /// Original retryable failure.
        error: DetailedError,
    },
}

/// Logging decision emitted inside the listener's terminal acknowledgement span.
#[derive(Clone, Copy)]
pub enum InboxSyncFailureLog {
    /// A refused operation has already been enqueued for retry.
    Deferred,
    /// A terminal failure gives up this delivery.
    Permanent,
}

impl InboxSyncFailureLog {
    /// Preserve the original event's Display error and Debug payload.
    /// The error lists its whole chain, so a database failure keeps its cause.
    pub fn record(self, data: &InboxSyncPubsubMessage, e: &DetailedError) {
        match self {
            Self::Deferred => {
                tracing::debug!(error = %format_args!("{}: {:#}", e.reason, e.source), payload = format!("{:?}", data.operation), "Rate-limited inbox sync message deferred. The message will be deleted.");
            }
            Self::Permanent => {
                tracing::error!(error = %format_args!("{}: {:#}", e.reason, e.source), payload = format!("{:?}", data.operation), "Non-retryable error processing inbox sync message. The message will be deleted.");
            }
        }
    }
}

/// Processes inbox updates through the original provider and persistence boundaries.
#[derive(Clone)]
pub struct InboxSyncService<L, R, G, Q, E> {
    /// Existing delivered-inbox lookup.
    pub links: L,
    /// Stored message facts and atomic changes.
    pub repository: R,
    /// Gmail reads through the existing admission gate.
    pub gmail: G,
    /// Primary and retry publication.
    pub queue: Q,
    /// Existing event broker and best-effort refresh.
    pub effects: E,
    /// Whether the delivery came from the retry queue.
    pub retry_worker: bool,
    /// Existing host feature switches for importing messages.
    pub features: InboxSyncFeatures,
}

impl<L, R, G, Q, E> InboxSyncService<L, R, G, Q, E>
where
    L: GmailOpsLinks,
    R: InboxSyncImportRepository,
    G: InboxSyncImportGmail,
    Q: InboxSyncQueue,
    E: MacroEventBroker + InboxSyncRefresher + InboxSyncImportEffects,
{
    /// Decide admission, processing, and the listener's acknowledgement action.
    pub async fn process(
        &self,
        extracted: anyhow::Result<InboxSyncPubsubMessage>,
    ) -> InboxSyncDisposition {
        let data = match extracted {
            Ok(data) => data,
            Err(e) => {
                tracing::error!(error = %e, "Failed to extract message, this is non-retryable.");
                return InboxSyncDisposition::InvalidDelete(e);
            }
        };
        match inner_process_message(self, &data).await {
            Ok(()) => InboxSyncDisposition::DoneDelete,
            Err(ProcessingError::NonRetryable(error)) => {
                let log = if error.reason == FailureReason::GmailApiRateLimited {
                    InboxSyncFailureLog::Deferred
                } else {
                    InboxSyncFailureLog::Permanent
                };
                InboxSyncDisposition::FailureDelete { data, error, log }
            }
            Err(ProcessingError::Retryable(error)) => {
                InboxSyncDisposition::LeaveForRedelivery { data, error }
            }
        }
    }
}

#[tracing::instrument(skip(ctx))]
async fn inner_process_message<L, R, G, Q, E>(
    ctx: &InboxSyncService<L, R, G, Q, E>,
    data: &InboxSyncPubsubMessage,
) -> result::Result<(), ProcessingError>
where
    L: GmailOpsLinks,
    R: InboxSyncImportRepository,
    G: InboxSyncImportGmail,
    Q: InboxSyncQueue,
    E: MacroEventBroker + InboxSyncRefresher + InboxSyncImportEffects,
{
    let link = ctx
        .links
        .link(data.link_id)
        .await
        .map_err(|e| {
            ProcessingError::Retryable(DetailedError {
                reason: FailureReason::DatabaseQueryFailed,
                source: e
                    .into_original()
                    .context("Failed to fetch link from database"),
            })
        })?
        .ok_or_else(|| {
            ProcessingError::NonRetryable(DetailedError {
                reason: FailureReason::LinkNotFound,
                source: anyhow!("No link found for id {}", data.link_id),
            })
        })?;

    if !should_process(&link, &data.operation) {
        tracing::debug!(
            link_id = %link.id,
            is_sync_active = link.is_sync_active,
            needs_reauth = link.needs_reauth,
            "Skipping inbox sync operation for link"
        );
        return Ok(());
    }

    match &data.operation {
        InboxSyncOperation::GmailMessage(payload) => {
            gmail_message::gmail_message(ctx, &link, payload)
                .await
                .map_err(|e| prefix_error_source(e, "gmail_message"))?;
            tracing::debug!("Successfully processed gmail message operation");
        }
        InboxSyncOperation::UpsertMessage(payload) => {
            Box::pin(upsert_message::upsert_message(ctx, &link, payload))
                .await
                .map_err(|e| prefix_error_source(e, "upsert_message"))?;
            tracing::debug!("Successfully processed upsert message operation");
        }
        InboxSyncOperation::DeleteMessage(payload) => {
            delete_message(ctx, &link, payload)
                .await
                .map_err(|e| prefix_error_source(e, "delete_message"))?;
            tracing::debug!("Successfully processed delete message operation");
        }
        InboxSyncOperation::UpdateLabels(payload) => {
            update_labels(ctx, &link, payload)
                .await
                .map_err(|e| prefix_error_source(e, "remove_labels"))?;
            tracing::debug!("Successfully processed update labels operation");
        }
        InboxSyncOperation::LabelCatalog => {
            stored_catalog::refresh_if_due(ctx, &link).await;
        }
    }

    Ok(())
}

/// Whether inbox sync should process `operation` for `link`.
///
/// Gmail notifications for a link that needs reauth are skipped: listing their
/// changes needs the dead grant, and the untouched sync cursor lets the first
/// notification after the grant recovers catch up. Operations fanned out by an
/// earlier notification still run because the cursor has already moved past
/// them.
fn should_process(link: &Link, operation: &InboxSyncOperation) -> bool {
    match operation {
        InboxSyncOperation::GmailMessage(_) | InboxSyncOperation::LabelCatalog => {
            link.is_sync_active && !link.needs_reauth
        }
        InboxSyncOperation::UpsertMessage(_)
        | InboxSyncOperation::DeleteMessage(_)
        | InboxSyncOperation::UpdateLabels(_) => link.is_sync_active,
    }
}

/// Adds an operation name prefix to a ProcessingError's source field
fn prefix_error_source(error: ProcessingError, operation_name: &'static str) -> ProcessingError {
    match error {
        ProcessingError::Retryable(DetailedError { reason, source }) => {
            ProcessingError::Retryable(DetailedError {
                reason,
                source: source.context(operation_name),
            })
        }
        ProcessingError::NonRetryable(DetailedError { reason, source }) => {
            ProcessingError::NonRetryable(DetailedError {
                reason,
                source: source.context(operation_name),
            })
        }
    }
}

/// Emit the retry event under the listener's existing handler span.
pub fn record_retryable_error(data: &InboxSyncPubsubMessage, e: &DetailedError) {
    tracing::debug!(error = %format_args!("{}: {:#}", e.reason, e.source), payload = format!("{:?}", data.operation), "Retryable error processing inbox sync message.");
}

fn publish_email_event<B: MacroEventBroker>(broker: &B, event: &EmailMacroEvent) {
    let _ = broker
        .send_event(event)
        .inspect_err(|e| tracing::error!(error=?e, "failed to publish email macro event"));
}
