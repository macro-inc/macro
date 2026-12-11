use super::*;
use crate::mailbox::connection::ConnectionSourceError;
use email_types::service::{
    backfill::*,
    pubsub::{DetailedError, FailureReason, ProcessingError},
};
/// Removes every CRM source row owned by the user's email link within
/// `payload.team_id`, plus the team's contact / company rows orphaned
/// as a result (preserving companies with `email_sync = false`).
///
/// Triggered when a user is removed from a team. Counterpart to
/// [`populate_crm_for_user`]. Unlike the per-message
/// `DepopulateCrmContact` step, this bypasses the per-recipient
/// `link_has_sent_message_to` pre-check: the user's sent messages still
/// exist after team removal, but the team no longer cares about the
/// contacts on them — so we tear down based on link ownership inside
/// the team, not message presence.
///
/// No-ops (acks the message) when the user has no email link.
/// Team-deletion does NOT go through this path; the
/// `crm_companies.team_id` FK cascade handles it in macrodb.
#[tracing::instrument(skip(ctx, payload), err, fields(team_id = %payload.team_id))]
pub(super) async fn depopulate_crm_for_user<R, G, Q, E, C>(
    ctx: &BackfillService<R, G, Q, E, C>,
    payload: &DepopulateCrmForUserPayload,
) -> Result<(), ProcessingError>
where
    R: BackfillRepository,
    G: BackfillGmail,
    Q: BackfillQueue,
    E: BackfillEffects,
    C: BackfillCrm,
{
    let macro_id_str = payload.macro_id.0.as_ref();
    let email_address = payload.macro_id.email_str();

    // Tear down every mailbox owned by the leaving member (primary and secondary),
    // not just the primary link.
    let link_ids = ctx
        .repository
        .link_ids_for_owner(macro_id_str, email_address)
        .await
        .map_err(|e| {
            ProcessingError::Retryable(DetailedError {
                reason: FailureReason::DatabaseQueryFailed,
                source: e
                    .into_original()
                    .context("Failed to fetch links owned by departing user"),
            })
        })?;

    if link_ids.is_empty() {
        tracing::debug!("User has no email link; skipping CRM teardown");
    }
    for link_id in link_ids {
        ctx.crm
            .depopulate_departed_member_link_in_team(&payload.team_id, macro_id_str, &link_id)
            .await
            .map_err(|e| {
                ProcessingError::Retryable(DetailedError {
                    reason: FailureReason::DatabaseQueryFailed,
                    source: anyhow::Error::from(e)
                        .context("Failed to depopulate CRM for link in team"),
                })
            })?;
    }

    // If this member was the last connected team delegate for an enrolled
    // promoted shared inbox, revoke that team's shared consent and tear down
    // the shared inbox's records in this team.
    let orphaned_shared_links = ctx
        .crm
        .revoke_orphaned_shared_inboxes_in_team(&payload.team_id)
        .await
        .map_err(|e| {
            ProcessingError::Retryable(DetailedError {
                reason: FailureReason::DatabaseQueryFailed,
                source: anyhow::Error::from(e)
                    .context("Failed to revoke orphaned shared inboxes for team"),
            })
        })?;

    for (shared_link_id, token) in orphaned_shared_links {
        ctx.crm
            .depopulate_orphaned_link_in_team(&payload.team_id, &shared_link_id, token)
            .await
            .map_err(|e| {
                ProcessingError::Retryable(DetailedError {
                    reason: FailureReason::DatabaseQueryFailed,
                    source: anyhow::Error::from(e)
                        .context("Failed to depopulate CRM for orphaned shared inbox in team"),
                })
            })?;
    }

    Ok(())
}
