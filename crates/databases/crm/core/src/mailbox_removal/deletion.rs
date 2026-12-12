//! Deleting companies and people: they go to the Trash as one removal, which
//! whoever may delete records can restore for [`super::TRASH_DAYS`] days.
//!
//! A company takes its people. The team's `delete_records_role` setting says
//! who may delete, admins and owners unless it names owners only. As with a
//! mailbox removal, the preview's revision is a digest of what the deletion
//! takes, and a deletion whose records changed since is refused with
//! [`super::RemovalError::PreviewStale`].

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use utoipa::ToSchema;
use uuid::Uuid;

use super::RemovedRecord;

/// The rollout flag for deleting records, evaluated for the person who
/// deletes. Gates an agent's deletion review; the web gates Delete with it.
pub const DELETION_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_CRM_RECORD_DELETION;

/// The most records one deletion may name. A company's people go with it
/// and do not count.
pub const MAX_DELETE_RECORDS: usize = 500;

/// The most companies and people one deletion takes, the companies' people
/// included, so it finishes well inside the statement timeout while it holds
/// the team's privacy lock.
pub const MAX_DELETE_CASCADE: usize = 5_000;

/// What deleting some records would take, as the repository found them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeletionSet {
    /// Companies, sorted.
    pub companies: Vec<Uuid>,
    /// People named and the companies' people, sorted.
    pub contacts: Vec<Uuid>,
    /// The team companies' domains a block could keep out: lowercase,
    /// sorted, none a team member's mailbox uses.
    pub domains: Vec<String>,
    /// Companies email sync created.
    pub synced_companies: usize,
    /// Pipelines with an entry for one of the records.
    pub pipelines: usize,
    /// Records with a discussion.
    pub discussions: usize,
}

impl DeletionSet {
    /// The revision a preview hands out and a deletion must match: a digest
    /// of every record it would delete and every domain it could block.
    pub fn revision(&self) -> String {
        let mut digest = Sha256::new();
        digest.update(b"deletion");
        for ids in [&self.companies, &self.contacts] {
            digest.update((ids.len() as u64).to_be_bytes());
            for id in ids {
                digest.update(id.as_bytes());
            }
        }
        digest.update((self.domains.len() as u64).to_be_bytes());
        for domain in &self.domains {
            digest.update((domain.len() as u64).to_be_bytes());
            digest.update(domain.as_bytes());
        }
        format!("{:x}", digest.finalize())
    }
}

/// The records a deletion would take.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeletionPreviewRequest {
    /// The companies and people to delete, at most [`MAX_DELETE_RECORDS`].
    pub records: Vec<RemovedRecord>,
}

/// What deleting records would take.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeletionPreview {
    /// Companies that would be deleted.
    pub companies: u32,
    /// People that would be deleted, those of deleted companies included.
    pub contacts: u32,
    /// Pipelines with an entry for one of them. The entries wait in their
    /// pipelines while the records are in the Trash, and go when it deletes
    /// them for good.
    pub pipelines: u32,
    /// Records with a discussion, which waits in the Trash with them.
    pub discussions: u32,
    /// The companies' domains a deletion could block mail from, so email
    /// sync does not add them again.
    pub domains: Vec<String>,
    /// Companies email sync created rather than a person.
    pub synced_companies: u32,
    /// Send it back with the deletion; a deletion whose records changed
    /// since is refused.
    pub revision: String,
}

impl From<&DeletionSet> for DeletionPreview {
    fn from(set: &DeletionSet) -> Self {
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        Self {
            companies: count(set.companies.len()),
            contacts: count(set.contacts.len()),
            pipelines: count(set.pipelines),
            discussions: count(set.discussions),
            domains: set.domains.clone(),
            synced_companies: count(set.synced_companies),
            revision: set.revision(),
        }
    }
}

/// A request to delete records.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeletionCommand {
    /// The records the preview named.
    pub records: Vec<RemovedRecord>,
    /// The preview's revision.
    pub revision: String,
    /// A key the caller chooses once per deletion: sending the same request
    /// again returns the first deletion instead of deleting twice.
    pub request_key: Uuid,
    /// Block mail from the preview's domains. Restoring the deletion lifts
    /// the block; once the Trash deletes the records for good it stays.
    #[serde(default)]
    pub block_domains: bool,
}

/// What a deletion did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeletionOutcome {
    /// The deletion in the Trash.
    pub removal_id: Uuid,
    /// Deleted companies.
    pub companies: Vec<Uuid>,
    /// Deleted people.
    pub contacts: Vec<Uuid>,
    /// Domains it blocked mail from.
    pub blocked_domains: Vec<String>,
    /// When the Trash deletes them for good.
    pub purge_after: DateTime<Utc>,
}

/// What the repository committed for a deletion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletionCommitted {
    /// The deletion.
    pub outcome: DeletionOutcome,
    /// People at the deleted companies private to someone else, whom the
    /// deletion left without a company. Never shown to the actor.
    pub detached: Vec<Uuid>,
    /// The people each deleted company took with it, sorted by company.
    /// Empty when replayed.
    pub company_people: Vec<DeletedCompanyPeople>,
    /// True when the request key had already deleted them: nothing was
    /// written.
    pub replayed: bool,
}

/// The people a deleted company took with it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeletedCompanyPeople {
    /// The company.
    pub company: Uuid,
    /// Its Team people whom its viewers saw with it, sorted: not those
    /// archived on their own at a company that wasn't, whom plain members
    /// never saw.
    pub team: Vec<Uuid>,
    /// The actor's own private people at it, whom no one else saw, sorted.
    pub own: Vec<Uuid>,
}

impl DeletionCommand {
    /// The named companies and people, each sorted and without repeats.
    pub fn split(records: &[RemovedRecord]) -> (Vec<Uuid>, Vec<Uuid>) {
        let (mut companies, mut contacts) = (Vec::new(), Vec::new());
        for record in records {
            match record {
                RemovedRecord::Company { id } => companies.push(*id),
                RemovedRecord::Contact { id } => contacts.push(*id),
            }
        }
        for ids in [&mut companies, &mut contacts] {
            ids.sort_unstable();
            ids.dedup();
        }
        (companies, contacts)
    }
}
