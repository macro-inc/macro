use super::*;
use crate::mailbox::connection::ConnectionSourceError;
use email_types::service::{
    backfill::*,
    link,
    pubsub::{DetailedError, FailureReason, ProcessingError},
};
/// Removes a contact from the CRM tables for one `(link, contact_email)`
/// when a sent message is deleted.
///
/// Fanned out one-per-recipient from `delete_message` in the inbox-sync
/// worker. The cascade drops the per-link `crm_contact_sources` row, then
/// the contact and its company when mailbox teardown would delete them:
/// the link was the contact's only source and nobody worked on them or the
/// company. See
/// [`crm_core::companies_repo::CompaniesRepository::depopulate_contact`].
///
/// Pre-check: before invoking the CRM cascade we verify via
/// the stored-message lookup that
/// this link no longer has any message (sent or received) involving
/// `contact_email`. Sources track interactions in both directions, so
/// the row must stay until both directions are gone. If a sibling
/// message still exists in either direction, we ack the job without
/// touching CRM — duplicate enqueues from retries or out-of-order
/// processing land here.
///
/// The check runs outside the CRM crate's advisory lock, so a brand-new
/// sent message landing in the microseconds between the check and the
/// cascade could see a transient deleted state; the populate path on
/// that new message re-creates the rows on its next run.
#[tracing::instrument(skip(ctx, link, p), err, fields(link_id = %link.id))]
pub(super) async fn depopulate_crm_contact<R, G, Q, E, C>(
    ctx: &BackfillService<R, G, Q, E, C>,
    link: &link::Link,
    p: &DepopulateCrmContactPayload,
) -> Result<(), ProcessingError>
where
    R: BackfillRepository,
    G: BackfillGmail,
    Q: BackfillQueue,
    E: BackfillEffects,
    C: BackfillCrm,
{
    let macro_user_id = link.macro_id.to_string();

    let teams = ctx
        .crm
        .get_team_ids_for_link(&link.id, &macro_user_id, false)
        .await
        .map_err(|e| {
            ProcessingError::Retryable(DetailedError {
                reason: FailureReason::DatabaseQueryFailed,
                source: anyhow::Error::from(e).context("Failed to look up team for link.macro_id"),
            })
        })?;

    if teams.is_empty() {
        tracing::debug!("User has no team; skipping CRM depopulation");
        return Ok(());
    }

    let still_has_any = ctx
        .repository
        .has_contact_messages(link.id, &p.contact_email)
        .await
        .map_err(|e| {
            ProcessingError::Retryable(DetailedError {
                reason: FailureReason::DatabaseQueryFailed,
                source: e
                    .into_original()
                    .context("Failed to check remaining messages with contact"),
            })
        })?;

    if still_has_any {
        tracing::debug!(
            "Link still has other messages with contact (sent or received); skipping depopulation"
        );
        return Ok(());
    }

    for team_id in teams {
        let outcome = ctx
            .crm
            .depopulate_contact(&team_id, &link.id, &p.contact_email)
            .await
            .map_err(|e| {
                ProcessingError::Retryable(DetailedError {
                    reason: FailureReason::DatabaseQueryFailed,
                    source: anyhow::Error::from(e).context("Failed to depopulate CRM contact"),
                })
            })?;

        if outcome.removed_anything() {
            tracing::info!(
                team_id = %team_id,
                source_deleted = outcome.source_deleted,
                contact_deleted = outcome.contact_deleted,
                company_deleted = outcome.company_deleted,
                "Depopulated CRM contact"
            );
        }
    }

    Ok(())
}
