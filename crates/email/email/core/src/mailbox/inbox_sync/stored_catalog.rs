//! Which label catalog inbox sync works from.
//!
//! Pushes work from the stored catalog. Gmail's own is read again when a
//! message names a label the stored catalog lacks, while
//! `enable-gmail-label-change-reads` is on when a push moves Gmail's history
//! without recording a message change (Gmail pushes for a label created,
//! renamed or deleted, and records nothing), and otherwise at most once per
//! mailbox every [`CATALOG_REFRESH_EVERY`], for the renames and deletions
//! Gmail's history doesn't record. Gmail keeps the ids of some labels deleted
//! long ago on old messages without listing them; an id a fresh read lacked is
//! remembered for the window, so it doesn't send every such message to Gmail.

use super::super::telemetry::span_int;
use super::*;
use email_types::service::label::system_labels;
use std::collections::BTreeSet;
use std::time::Duration;
use tracing::field;

/// How long the stored catalog serves pushes before Gmail's is read again.
pub const CATALOG_REFRESH_EVERY: Duration = Duration::from_secs(5 * 60);

/// Refreshes the stored catalog from Gmail when this mailbox's window has
/// passed, and tells the owner's open tabs when it changed. It never fails the
/// push: a refresh that can't run leaves the stored catalog in place until the
/// next window. Says whether it claimed the window, so read or tried to read
/// Gmail's catalog.
#[tracing::instrument(
    name = "inbox_sync.label_catalog_refresh",
    skip_all,
    fields(
        link_id = %link.id,
        catalog.refresh = field::Empty,
        catalog.changed = field::Empty,
    )
)]
pub(super) async fn refresh_if_due<L, R, G, Q, E>(
    ctx: &InboxSyncService<L, R, G, Q, E>,
    link: &Link,
) -> bool
where
    R: InboxSyncCatalog,
    G: InboxSyncImportGmail,
    Q: InboxSyncQueue,
    E: InboxSyncCatalogRefresh + InboxSyncRefresher,
{
    let span = tracing::Span::current();
    match ctx
        .effects
        .claim_catalog_refresh(link.id, CATALOG_REFRESH_EVERY)
        .await
    {
        Ok(true) => {}
        Ok(false) => {
            span.record("catalog.refresh", "not_due");
            return false;
        }
        Err(error) => {
            span.record("catalog.refresh", "claim_failed");
            tracing::warn!(error = ?error, "could not claim the label catalog refresh; the stored catalog stays");
            return false;
        }
    }
    refresh_and_announce(ctx, link).await;
    true
}

/// Reads Gmail's catalog for a push whose history records no message change,
/// inside the window too: Gmail pushes for a label created, renamed or deleted
/// and records nothing for it, which mail never does, so a burst of mail still
/// reads the catalog once a window. It never fails the push.
#[tracing::instrument(
    name = "inbox_sync.label_catalog_change",
    skip_all,
    fields(
        link_id = %link.id,
        catalog.refresh = field::Empty,
        catalog.changed = field::Empty,
    )
)]
pub(super) async fn refresh_for_unrecorded_change<L, R, G, Q, E>(
    ctx: &InboxSyncService<L, R, G, Q, E>,
    link: &Link,
) where
    R: InboxSyncCatalog,
    G: InboxSyncImportGmail,
    Q: InboxSyncQueue,
    E: InboxSyncCatalogRefresh + InboxSyncRefresher,
{
    refresh_and_announce(ctx, link).await;
}

/// Records the outcome on the caller's span, whose fields name it.
async fn refresh_and_announce<L, R, G, Q, E>(ctx: &InboxSyncService<L, R, G, Q, E>, link: &Link)
where
    R: InboxSyncCatalog,
    G: InboxSyncImportGmail,
    Q: InboxSyncQueue,
    E: InboxSyncCatalogRefresh + InboxSyncRefresher,
{
    let span = tracing::Span::current();
    match refresh(ctx, link).await {
        Ok(changed) => {
            span.record("catalog.refresh", "refreshed");
            span.record("catalog.changed", changed);
            if changed {
                announce_catalog_change(ctx, link).await;
            }
        }
        Err(error) => {
            span.record("catalog.refresh", "failed");
            tracing::warn!(error = ?error, "could not refresh the label catalog; the stored catalog stays");
        }
    }
}

/// Makes sure the stored catalog holds every user label `labels` names before
/// a message carrying them is stored, reading Gmail's catalog when one is new.
/// A label missing from the catalog would otherwise be dropped from the
/// message. A catalog that changed is announced to the owner's open tabs.
#[tracing::instrument(
    name = "inbox_sync.label_catalog_lookup",
    skip_all,
    fields(
        link_id = %link.id,
        catalog.lookup = field::Empty,
        labels.unknown = field::Empty,
        labels.unlisted = field::Empty,
    )
)]
pub(super) async fn cover_labels<'a, L, R, G, Q, E>(
    ctx: &InboxSyncService<L, R, G, Q, E>,
    link: &Link,
    labels: impl IntoIterator<Item = &'a str>,
    operation: impl FnOnce() -> InboxSyncOperation,
) -> result::Result<(), ProcessingError>
where
    R: InboxSyncCatalog,
    G: InboxSyncImportGmail,
    Q: InboxSyncQueue,
    E: InboxSyncCatalogRefresh + InboxSyncRefresher,
{
    let span = tracing::Span::current();
    let named: BTreeSet<&str> = labels
        .into_iter()
        .filter(|label| !system_labels::is_system(label))
        .collect();
    if named.is_empty() {
        span.record("catalog.lookup", "skipped");
        return Ok(());
    }

    let stored = ctx.repository.stored_catalog(link.id).await.map_err(|e| {
        ProcessingError::Retryable(DetailedError {
            reason: FailureReason::DatabaseQueryFailed,
            source: e
                .into_original()
                .context("Failed to read the stored label catalog"),
        })
    })?;
    let unknown: Vec<&str> = named
        .into_iter()
        .filter(|label| !stored.iter().any(|known| known.provider_label_id == *label))
        .collect();
    if unknown.is_empty() {
        span.record("catalog.lookup", "hit");
        return Ok(());
    }
    let unlisted = ctx
        .effects
        .unlisted_labels(link.id)
        .await
        .inspect_err(|error| {
            tracing::warn!(error = ?error, "could not read the unlisted labels; reading Gmail's catalog");
        })
        .unwrap_or_default();
    let unknown: Vec<&str> = unknown
        .into_iter()
        .filter(|label| !unlisted.iter().any(|known| known == label))
        .collect();
    if unknown.is_empty() {
        span.record("catalog.lookup", "unlisted");
        return Ok(());
    }
    span.record("catalog.lookup", "miss");
    span.record("labels.unknown", span_int(unknown.len()));

    let labels = match ctx.gmail.catalog(link.id).await {
        Ok(labels) => labels,
        Err(error) => {
            return Err(handle_operation_error(
                &ctx.queue,
                ctx.retry_worker,
                link.id,
                operation(),
                error,
            )
            .await);
        }
    };
    let changed = sync_labels(
        &ctx.repository,
        &ctx.queue,
        link.id,
        &link.macro_id,
        &labels,
    )
    .await
    .map_err(|e| {
        ProcessingError::Retryable(DetailedError {
            reason: FailureReason::DatabaseQueryFailed,
            source: e.context("Failed to reconcile labels"),
        })
    })?;
    if changed {
        announce_catalog_change(ctx, link).await;
    }

    // Only an id this fresh read lacked is remembered, so a label made in
    // Gmail later in the window still gets read.
    let lacked: Vec<String> = unknown
        .into_iter()
        .filter(|label| {
            !labels
                .iter()
                .any(|listed| listed.provider_label_id == *label)
        })
        .map(str::to_owned)
        .collect();
    span.record("labels.unlisted", span_int(lacked.len()));
    if !lacked.is_empty()
        && let Err(error) = ctx
            .effects
            .remember_unlisted_labels(link.id, lacked, CATALOG_REFRESH_EVERY)
            .await
    {
        tracing::warn!(error = ?error, "could not remember the unlisted labels");
    }
    Ok(())
}

/// Open tabs read the catalog again, so a label added, renamed or removed in
/// Gmail shows without a reload.
async fn announce_catalog_change<L, R, G, Q, E>(ctx: &InboxSyncService<L, R, G, Q, E>, link: &Link)
where
    E: InboxSyncCatalogRefresh + InboxSyncRefresher,
{
    let owner = link.macro_id.as_ref();
    let delegates = ctx
        .effects
        .catalog_delegates(link.id, owner)
        .await
        .unwrap_or_else(|error| {
            tracing::warn!(error = ?error, "could not list the mailbox's delegates; only the owner's tabs read its labels again");
            Vec::new()
        });
    let delegates = delegates
        .iter()
        .map(String::as_str)
        .filter(|delegate| *delegate != owner);
    for viewer in std::iter::once(owner).chain(delegates) {
        ctx.effects
            .refresh(viewer, InboxSyncRefresh::LabelCatalog(link.id))
            .await;
    }
}

async fn refresh<L, R, G, Q, E>(
    ctx: &InboxSyncService<L, R, G, Q, E>,
    link: &Link,
) -> anyhow::Result<bool>
where
    R: InboxSyncCatalog,
    G: InboxSyncImportGmail,
    Q: InboxSyncQueue,
{
    let labels = ctx.gmail.catalog(link.id).await?;
    sync_labels(
        &ctx.repository,
        &ctx.queue,
        link.id,
        &link.macro_id,
        &labels,
    )
    .await
}
