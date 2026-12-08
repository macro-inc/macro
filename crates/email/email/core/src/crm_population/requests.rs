//! Asking for populations: one queued message per correspondent at a time.

use super::ports::{PendingContacts, PopulationQueue};
use email_types::service::backfill::{PopulateCrmContactPayload, PopulateCrmPolicyPayload};
use email_types::service::crm_population::{CrmPopulationContact, CrmPopulationMessage};
use std::collections::BTreeMap;
use uuid::Uuid;

/// Records population requests and sends the messages they need.
#[derive(Clone)]
pub struct CrmPopulationRequests<P, Q> {
    /// Pending entries with their merged hints.
    pub pending: P,
    /// The population queue.
    pub queue: Q,
}

impl<P: PendingContacts, Q: PopulationQueue> CrmPopulationRequests<P, Q> {
    /// Asks for each correspondent of `link` to be populated.
    ///
    /// A correspondent whose message is still queued only merges its hints
    /// into the pending entry. When the record's answer is lost, every request
    /// is sent with the claim it asked for: one the record gave its entry runs
    /// as usual, one it absorbed recovers stored live hints (or forwards its
    /// historical hints), and one it
    /// never recorded runs on its own hints, where a missing request would
    /// leave the CRM behind until the next mail. Unconfirmed sends retain
    /// their claim so a producer retry sends with the same deduplication ID.
    #[tracing::instrument(
        name = "crm.population.request",
        skip_all,
        fields(link_id = %link_id, requested = contacts.len(), sent = tracing::field::Empty),
        err
    )]
    pub async fn request(
        &self,
        link_id: Uuid,
        contacts: Vec<PopulateCrmContactPayload>,
    ) -> anyhow::Result<()> {
        if contacts.is_empty() {
            return Ok(());
        }

        let requests: Vec<(Uuid, PopulateCrmContactPayload)> = merge_contacts(contacts)
            .into_iter()
            .map(|contact| (Uuid::now_v7(), contact))
            .collect();
        let claimed: Vec<(Uuid, PopulateCrmContactPayload)> = match self
            .pending
            .record(link_id, &requests)
            .await
        {
            Ok(held) => requests
                .into_iter()
                .zip(held)
                .filter_map(|((_, contact), claim)| claim.map(|claim| (claim, contact)))
                .collect(),
            Err(error) => {
                tracing::warn!(error = ?error, "could not record CRM population requests; sending each");
                requests
            }
        };
        tracing::Span::current().record("sent", claimed.len());
        if claimed.is_empty() {
            return Ok(());
        }

        let messages = claimed
            .iter()
            .map(|(claim, contact)| {
                let message = CrmPopulationMessage::Contact(CrmPopulationContact {
                    uncoalesced: false,
                    link_id,
                    claim: *claim,
                    contact: contact.clone(),
                });
                (*claim, message)
            })
            .collect();
        self.queue.send(messages).await?;
        if let Err(error) = self.pending.confirm(link_id, &claimed).await {
            // SQS already owns the work. A lost confirmation only makes a
            // later request resend the same ID until delivery confirms it.
            tracing::warn!(error = ?error, "could not confirm queued CRM population claims");
        }
        Ok(())
    }
}

/// Queues one page of a mailbox's durable email history. Pages are not
/// merged: the history's own cursor decides what each one covers.
pub async fn queue_policy_page<Q: PopulationQueue>(
    queue: &Q,
    page: PopulateCrmPolicyPayload,
) -> anyhow::Result<()> {
    queue
        .send(vec![(
            Uuid::now_v7(),
            CrmPopulationMessage::PolicyPage(page),
        )])
        .await
}

/// Sends best-effort postcommit work without claiming a pending entry. A
/// producer that cannot retry must never absorb another producer's request
/// into its own send: that would leave the accepted request without an owner.
#[tracing::instrument(name = "crm.population.postcommit", skip_all, fields(%link_id, requested = contacts.len()), err)]
pub async fn queue_contacts<Q: PopulationQueue>(
    queue: &Q,
    link_id: Uuid,
    contacts: Vec<PopulateCrmContactPayload>,
) -> anyhow::Result<()> {
    if contacts.is_empty() {
        return Ok(());
    }
    let messages = merge_contacts(contacts)
        .into_iter()
        .map(|contact| {
            let claim = Uuid::now_v7();
            (
                claim,
                CrmPopulationMessage::Contact(CrmPopulationContact {
                    uncoalesced: true,
                    link_id,
                    claim,
                    contact,
                }),
            )
        })
        .collect();
    queue.send(messages).await
}

/// Merge a batch before assigning claims, preserving the latest supplied name.
fn merge_contacts(contacts: Vec<PopulateCrmContactPayload>) -> Vec<PopulateCrmContactPayload> {
    let mut merged = BTreeMap::<(String, bool), PopulateCrmContactPayload>::new();
    for contact in contacts {
        let key = (contact.contact_email.clone(), contact.live_mail);
        match merged.entry(key) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(contact);
            }
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                let held = entry.get_mut();
                held.first_at = held.first_at.min(contact.first_at);
                held.last_at = held.last_at.max(contact.last_at);
                held.is_sent |= contact.is_sent;
                if contact
                    .contact_name
                    .as_ref()
                    .is_some_and(|name| !name.is_empty())
                {
                    held.contact_name = contact.contact_name;
                }
            }
        }
    }
    merged.into_values().collect()
}
