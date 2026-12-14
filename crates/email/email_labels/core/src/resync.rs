//! Writing Gmail's labels for a stored message without undoing Macro's own
//! label writes.
//!
//! Gmail's answer for a message may predate a label write Macro made while it
//! was fetched, or one Gmail has not confirmed yet. Such labels keep their
//! stored state, and so do the read and starred flags they drive.

use crate::statements::LabelStatements;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// What a re-sync of a stored message read before fetching it from Gmail.
#[derive(Debug, Clone, Default)]
pub struct ResyncSnapshot {
    /// The message's provider labels before the fetch.
    pub stored_labels: Vec<String>,
    /// Labels with a pending Macro write just before or just after the fetch.
    pub pending_labels: Vec<String>,
}

/// The labels whose stored state survives writing `gmail_labels`, sorted and
/// without duplicates: those with a pending write and, on a re-sync, those
/// where Gmail agrees with what was stored before the fetch (`stored_now` is
/// the message's stored labels at write time).
pub fn kept_labels(
    mut pending: Vec<String>,
    gmail_labels: &[String],
    resync: Option<(&ResyncSnapshot, Vec<String>)>,
) -> Vec<String> {
    if let Some((snapshot, stored_now)) = resync {
        pending.extend(snapshot.pending_labels.iter().cloned());
        pending.extend(
            stored_now
                .into_iter()
                .chain(gmail_labels.iter().cloned())
                .chain(snapshot.stored_labels.iter().cloned())
                .filter(|label| {
                    gmail_labels.contains(label) == snapshot.stored_labels.contains(label)
                }),
        );
    }
    pending.sort_unstable();
    pending.dedup();
    pending
}

/// Replace a stored message's labels with Gmail's `gmail_labels`, keeping
/// [`kept_labels`] as they are. Returns the kept labels so the caller can keep
/// the flags they drive. A re-sync holds the thread's label-write lock.
pub async fn write_gmail_labels<Q: LabelStatements>(
    tx: &mut Q,
    link_id: Uuid,
    message_id: Uuid,
    gmail_labels: &[String],
    resync: Option<&ResyncSnapshot>,
) -> anyhow::Result<Vec<String>> {
    let pending = tx.pending_provider_label_ids(message_id).await?;
    let resync = match resync {
        Some(snapshot) => Some((snapshot, tx.stored_provider_label_ids(message_id).await?)),
        None => None,
    };
    let kept = kept_labels(pending, gmail_labels, resync);
    tx.insert_message_labels(link_id, message_id, gmail_labels, true, &kept)
        .await?;
    Ok(kept)
}
