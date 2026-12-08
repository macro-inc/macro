use super::{
    CleanupCandidates, CleanupClock, CleanupCrm, CleanupJobs, CleanupMailbox, CleanupQueue,
    CrmCleanupService,
};
use email_types::email::service::pubsub::{DetailedError, FailureReason, ProcessingError};
use uuid::Uuid;

/// Processes one cleanup candidate: claims (deletes) the candidate row, then
/// depopulates the CRM contact if the link no longer has any message (sent or
/// received) involving `contact_email`. The message scan only runs when CRM
/// has a contact for `contact_email` to act on; most candidates are addresses
/// CRM never tracked.
///
/// The claim happens *before* the gate check so that a message delete landing
/// mid-processing re-inserts a fresh candidate for the next nightly run
/// instead of being swallowed. We proceed even when the row is already gone —
/// a redelivery after a mid-processing failure must still run the gate, and a
/// duplicate dispatch just performs one redundant (cheap) check.
///
/// The gate runs outside the CRM crate's advisory lock, so a brand-new sent
/// message landing between the check and the cascade could see a transient
/// deleted state; the populate path on that new message re-creates the rows.
#[tracing::instrument(skip(ctx, contact_email), err, fields(link_id = %link_id))]
pub(super) async fn process_candidate<R, C, Q, T>(
    ctx: &CrmCleanupService<R, C, Q, T>,
    link_id: Uuid,
    contact_email: &str,
) -> Result<(), ProcessingError>
where
    R: CleanupJobs + CleanupCandidates + CleanupMailbox,
    C: CleanupCrm,
    Q: CleanupQueue,
    T: CleanupClock,
{
    let claimed = ctx
        .repository
        .claim_candidate(link_id, contact_email)
        .await
        .map_err(|e| {
            ProcessingError::Retryable(DetailedError {
                reason: FailureReason::DatabaseQueryFailed,
                source: e.context("Failed to claim crm cleanup candidate"),
            })
        })?;

    if !claimed {
        tracing::debug!("Candidate row already claimed (duplicate dispatch or redelivery)");
    }

    let link = match ctx.repository.fetch_link_by_id(link_id).await {
        Ok(Some(link)) => link,
        Ok(None) => {
            // Link deleted since the candidate was written; its CRM sources are
            // torn down by the link-deletion flow.
            tracing::debug!("Link no longer exists; skipping CRM cleanup");
            return Ok(());
        }
        Err(e) => {
            return Err(ProcessingError::Retryable(DetailedError {
                reason: FailureReason::DatabaseQueryFailed,
                source: e.context("Failed to fetch link for crm cleanup"),
            }));
        }
    };

    let teams = ctx
        .crm_service
        .get_team_ids_for_link(&link.id, link.macro_id.as_ref(), false)
        .await
        .map_err(|e| {
            ProcessingError::Retryable(DetailedError {
                reason: FailureReason::DatabaseQueryFailed,
                source: anyhow::Error::from(e).context("Failed to look up teams for link"),
            })
        })?;

    if teams.is_empty() {
        tracing::debug!("Link has no associated team; skipping CRM cleanup");
        return Ok(());
    }

    // Without a target `depopulate_contact` is a no-op, so the message scan
    // below could not change the outcome.
    let mut target_teams = Vec::with_capacity(teams.len());
    for team_id in teams {
        let has_target = ctx
            .crm_service
            .has_depopulate_target(&team_id, contact_email)
            .await
            .map_err(|e| {
                ProcessingError::Retryable(DetailedError {
                    reason: FailureReason::DatabaseQueryFailed,
                    source: anyhow::Error::from(e)
                        .context("Failed to check for a CRM contact to tear down"),
                })
            })?;
        if has_target {
            target_teams.push(team_id);
        }
    }

    if target_teams.is_empty() {
        tracing::debug!("No CRM contact to tear down; skipping message scan");
        return Ok(());
    }

    let still_has_any = ctx
        .repository
        .link_has_any_message_with(link.id, contact_email)
        .await
        .map_err(|e| {
            ProcessingError::Retryable(DetailedError {
                reason: FailureReason::DatabaseQueryFailed,
                source: e.context("Failed to check remaining messages with contact"),
            })
        })?;

    if still_has_any {
        tracing::debug!(
            "Link still has messages with contact (sent or received); skipping depopulation"
        );
        return Ok(());
    }

    for team_id in target_teams {
        let outcome = ctx
            .crm_service
            .depopulate_contact(&team_id, &link.id, contact_email)
            .await
            .map_err(|e| {
                ProcessingError::Retryable(DetailedError {
                    reason: FailureReason::DatabaseQueryFailed,
                    source: anyhow::Error::from(e).context("Failed to depopulate CRM contact"),
                })
            })?;

        // The only record of work actually done: every other branch here is a
        // skip, so without this a run's real teardown count is unobservable.
        if outcome.removed_anything() {
            tracing::info!(
                team_id = %team_id,
                source_deleted = outcome.source_deleted,
                contact_deleted = outcome.contact_deleted,
                company_deleted = outcome.company_deleted,
                "Depopulated CRM contact"
            );
        } else {
            tracing::debug!("Nothing to tear down for contact; skipping depopulation");
        }
    }

    Ok(())
}
