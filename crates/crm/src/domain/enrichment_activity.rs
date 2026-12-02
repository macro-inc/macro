//! Restartable CRM directory enrichment history fan-out.

use crate::domain::model::CrmError;

/// One committed batch, with no directory contents exposed to telemetry.
#[derive(Debug)]
pub enum EnrichmentBatch {
    /// No queued enrichment is currently ready.
    Idle,
    /// Progress was committed for one job.
    Progress,
}

/// Atomic storage capability for one bounded enrichment batch.
pub trait EnrichmentActivityStore: Send + Sync {
    /// Lock one queued resolution, emit at most one company and 250 contact
    /// events, and commit the matching cursor advance or job completion.
    fn process_next_batch(&self) -> impl Future<Output = Result<EnrichmentBatch, CrmError>> + Send;
}

/// Drains committed directory resolutions without tying a transaction to a
/// whole domain or to the lifetime of a worker process.
pub struct EnrichmentActivityWorker<S> {
    store: S,
}

impl<S: EnrichmentActivityStore> EnrichmentActivityWorker<S> {
    /// Compose a worker from its storage port.
    pub fn new(store: S) -> Self {
        Self { store }
    }

    /// Process one bounded transaction; `false` means no job is ready.
    pub async fn process_next_batch(&self) -> Result<bool, CrmError> {
        Ok(matches!(
            self.store.process_next_batch().await?,
            EnrichmentBatch::Progress
        ))
    }

    /// Limit one scheduling turn so other consumers can make progress.
    pub async fn process_batches(&self, limit: usize) -> Result<usize, CrmError> {
        let mut processed = 0;
        while processed < limit && self.process_next_batch().await? {
            processed += 1;
        }
        Ok(processed)
    }
}

/// The cursor transition and public history for one bounded page.
pub enum PageDecision {
    /// Every company in the resolved domain was visited.
    Completed,
    /// The company is done and the next batch starts at its successor.
    CompanyDone {
        /// Content-free company and contact events.
        events: Vec<activity::Activity>,
        /// Completed company cursor.
        company: uuid::Uuid,
    },
    /// More contacts remain for this company.
    ContactsRemain {
        /// Content-free company and contact events.
        events: Vec<activity::Activity>,
        /// Company with more contacts.
        company: uuid::Uuid,
        /// Last processed contact cursor.
        last_contact: uuid::Uuid,
    },
}

fn edited(
    operation: uuid::Uuid,
    kind: activity::EntityType,
    record: uuid::Uuid,
    at: chrono::DateTime<chrono::Utc>,
) -> activity::Activity {
    // Distinct source per entity: activity derives its stored id from
    // (source, ordinal), so repeating a page cannot duplicate history.
    let source = uuid::Uuid::new_v5(&operation, format!("{}:{record}", kind.as_ref()).as_bytes());
    activity::Activity::attributed(
        source,
        0,
        activity::Attribution::direct(activity::Actor::new_from_bot(bot_id::MACRO_SYSTEM_BOT_ID)),
        kind,
        record.to_string(),
        activity::CommonAction::Edited,
        at,
    )
}

/// Decide which facts and cursor transition a claimed page commits together.
/// `company` is the current company, or the next one after the completed cursor.
pub fn plan_page(
    operation: uuid::Uuid,
    at: chrono::DateTime<chrono::Utc>,
    current_company: Option<uuid::Uuid>,
    company: Option<uuid::Uuid>,
    contacts: &[uuid::Uuid],
) -> PageDecision {
    let Some(company) = company else {
        return PageDecision::Completed;
    };
    let mut events = Vec::with_capacity(contacts.len() + 1);
    if current_company.is_none() {
        events.push(edited(
            operation,
            activity::EntityType::CrmCompany,
            company,
            at,
        ));
    }
    events.extend(
        contacts
            .iter()
            .map(|id| edited(operation, activity::EntityType::CrmContact, *id, at)),
    );
    if contacts.len() == 250 {
        PageDecision::ContactsRemain {
            events,
            company,
            last_contact: contacts[249],
        }
    } else {
        PageDecision::CompanyDone { events, company }
    }
}
