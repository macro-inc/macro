//! Label ids an import leaves off its messages because Gmail's label list
//! doesn't name them: Gmail keeps the ids of some labels deleted long ago on
//! old messages, and shows no label for them either.

use super::*;
use models_email::service::{label::system_labels, message::Message};
use std::collections::BTreeSet;
use uuid::Uuid;

/// Records on the thread's span how many of its user label ids the stored
/// catalog lacks, and logs them once per import. The insert skipped them.
pub(super) async fn report<R, G, Q, E, C>(
    ctx: &BackfillService<R, G, Q, E, C>,
    job: Uuid,
    link: Uuid,
    messages: &[Message],
) where
    R: BackfillRepository,
    E: BackfillEffects,
{
    let named: BTreeSet<&str> = messages
        .iter()
        .flat_map(|message| message.labels.iter())
        .map(|label| label.provider_label_id.as_str())
        .filter(|label| !system_labels::is_system(label))
        .collect();
    if named.is_empty() {
        return;
    }
    let stored = match ctx.repository.stored_catalog(link).await {
        Ok(stored) => stored,
        Err(error) => {
            tracing::debug!(error = ?error.source, "could not read the stored label catalog to count unlisted labels");
            return;
        }
    };
    let unlisted = named
        .iter()
        .filter(|label| {
            !stored
                .iter()
                .any(|known| known.provider_label_id == **label)
        })
        .count();
    tracing::Span::current().record(
        "labels.unlisted",
        i64::try_from(unlisted).unwrap_or(i64::MAX),
    );
    if unlisted == 0 {
        return;
    }
    match ctx.effects.claim_unlisted_labels_report(job).await {
        Ok(true) => tracing::info!(
            link_id = %link,
            job_id = %job,
            labels.unlisted = unlisted,
            "imported messages carry label ids Gmail's label list doesn't name; they are left off"
        ),
        Ok(false) => {}
        Err(error) => {
            tracing::debug!(error = ?error, "could not claim the import's unlisted labels report")
        }
    }
}
