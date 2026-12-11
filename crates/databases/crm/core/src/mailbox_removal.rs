//! Removing what one mailbox alone added to a team's CRM, and the Trash the
//! removed records wait in.
//!
//! A person qualifies when the mailbox is their only source and nobody has
//! worked on them; a company when it has people, every one of them
//! qualifies and nobody has worked on it. A company kept because someone
//! worked on it keeps its people. An archived company is the team's
//! exclusion of its domains, which only an admin or owner can lift, so it
//! qualifies only for their removals. The repository owns that rule as one query
//! that a preview and a removal share, so the counts a preview shows are what
//! a removal deletes: the removal reruns it under row locks and refuses with
//! [`RemovalError::PreviewStale`] when the set changed.
//!
//! Removed records are deleted, with a copy kept for [`TRASH_DAYS`] days, from
//! which they can be restored under their own ids. A member deleting records
//! puts them in the same Trash ([`deletion`]).

pub mod deletion;
pub mod service;

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use utoipa::ToSchema;
use uuid::Uuid;

use super::model::{CrmError, CrmPermissionRole};

/// How long removed records stay in the Trash before they are deleted for good.
pub const TRASH_DAYS: i64 = 30;

/// The most removals the Trash lists. Each lasts 30 days.
pub const TRASH_LIST_LIMIT: i64 = 100;

/// The most companies, and separately people, one removal's detail lists;
/// Restore all still restores every record.
pub const TRASH_DETAIL_LIMIT: i64 = 500;

/// A mailbox that shares, or has shared, email with the team's CRM.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SharedMailbox {
    /// The mailbox (`email_links.id`).
    pub link_id: Uuid,
    /// Its address.
    pub email: String,
    /// The member it belongs to, or the promoted shared inbox owner id.
    pub user_id: String,
    /// Whether it shares with the team now.
    pub sharing: bool,
    /// True when this row represents a promoted shared inbox rather than a member's mailbox.
    #[serde(default)]
    pub is_shared_inbox: bool,
}

/// What only one mailbox added, as the removal would find it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QualifiedRecords {
    /// Companies, sorted.
    pub companies: Vec<Uuid>,
    /// People, sorted.
    pub contacts: Vec<Uuid>,
    /// How many of the companies are archived.
    pub archived_companies: usize,
}

impl QualifiedRecords {
    /// The revision a preview hands out and a removal must match: a digest of
    /// the mailbox and every record it would remove.
    pub fn revision(&self, link_id: Uuid) -> String {
        let mut digest = Sha256::new();
        digest.update(link_id.as_bytes());
        digest.update((self.companies.len() as u64).to_be_bytes());
        for id in &self.companies {
            digest.update(id.as_bytes());
        }
        digest.update((self.contacts.len() as u64).to_be_bytes());
        for id in &self.contacts {
            digest.update(id.as_bytes());
        }
        digest.update((self.archived_companies as u64).to_be_bytes());
        format!("{:x}", digest.finalize())
    }

    /// Whether the mailbox added nothing that would go.
    pub fn is_empty(&self) -> bool {
        self.companies.is_empty() && self.contacts.is_empty()
    }
}

/// What removing a mailbox's records would take.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RemovalPreview {
    /// The mailbox.
    pub mailbox: SharedMailbox,
    /// Companies that would be removed.
    pub companies: u32,
    /// People that would be removed, those of removed companies included.
    pub contacts: u32,
    /// Archived companies among them. Removing one ends its domains' team
    /// exclusion until it is restored.
    pub archived_companies: u32,
    /// Send it back with the removal; a removal whose records changed since
    /// is refused.
    pub revision: String,
}

impl RemovalPreview {
    /// The preview of `records` for `mailbox`.
    pub fn new(mailbox: SharedMailbox, records: &QualifiedRecords) -> Self {
        Self {
            revision: records.revision(mailbox.link_id),
            companies: u32::try_from(records.companies.len()).unwrap_or(u32::MAX),
            contacts: u32::try_from(records.contacts.len()).unwrap_or(u32::MAX),
            archived_companies: u32::try_from(records.archived_companies).unwrap_or(u32::MAX),
            mailbox,
        }
    }
}

/// A request to remove what one mailbox alone added.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RemovalCommand {
    /// The mailbox.
    pub link_id: Uuid,
    /// The preview's revision.
    pub revision: String,
    /// A key the caller chooses once per removal: sending the same request
    /// again returns the first removal instead of removing twice.
    pub request_key: Uuid,
}

/// What a removal did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RemovalOutcome {
    /// The removal in the Trash; `None` when the mailbox added nothing that
    /// could go.
    pub removal_id: Option<Uuid>,
    /// Removed companies.
    pub companies: Vec<Uuid>,
    /// Removed people.
    pub contacts: Vec<Uuid>,
    /// When the Trash deletes them for good.
    pub purge_after: Option<DateTime<Utc>>,
    /// Whether this request stopped the mailbox sharing first.
    pub stopped_sharing: bool,
}

/// What the repository committed for a removal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovalCommitted {
    /// The removal in the Trash, `None` when nothing qualified.
    pub removal_id: Option<Uuid>,
    /// Removed companies.
    pub companies: Vec<Uuid>,
    /// Removed people.
    pub contacts: Vec<Uuid>,
    /// When the Trash deletes them for good.
    pub purge_after: Option<DateTime<Utc>>,
    /// True when the request key had already removed them: nothing was
    /// written.
    pub replayed: bool,
}

/// How many records a removal moved to the Trash: none when it took nothing
/// or failed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TrashedCounts {
    /// Companies.
    pub companies: u32,
    /// People.
    pub contacts: u32,
}

/// Who acts on a team's removals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovalScope {
    /// The team.
    pub team_id: Uuid,
    /// The acting member.
    pub actor: String,
    /// Whether they act as an admin or owner, which the repository checks
    /// again in its transaction.
    pub admin: bool,
}

impl RemovalScope {
    /// Whose removals the caller sees in the Trash: every one for an admin,
    /// their own for a member.
    pub fn removed_by_filter(&self) -> Option<&str> {
        (!self.admin).then_some(self.actor.as_str())
    }
}

/// What put records in the Trash.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    ToSchema,
    strum::EnumString,
    strum::AsRefStr,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum RemovalKind {
    /// Removing what one mailbox alone added.
    Mailbox,
    /// A member deleting records.
    Deletion,
}

/// One removal in the Trash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecordRemoval {
    /// The removal.
    pub id: Uuid,
    /// What put the records here.
    pub kind: RemovalKind,
    /// The mailbox whose records it removed, which may be gone since; none
    /// for a deletion.
    pub link_id: Option<Uuid>,
    /// That mailbox's address.
    pub mailbox: Option<String>,
    /// The member the mailbox belongs to.
    pub mailbox_user_id: Option<String>,
    /// Who removed them.
    pub removed_by: String,
    /// When.
    pub removed_at: DateTime<Utc>,
    /// When the Trash deletes them for good.
    pub purge_after: DateTime<Utc>,
    /// Companies still in the Trash.
    pub companies: u32,
    /// People still in the Trash.
    pub contacts: u32,
}

/// A removed company, as it was removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RemovedCompany {
    /// Its id, which a restore gives it back.
    pub id: Uuid,
    /// Its name, when it had one.
    pub name: Option<String>,
    /// Its first domain.
    pub domain: Option<String>,
    /// Its people in the same removal, restored with it.
    pub contacts: u32,
    /// Whether it was archived.
    pub hidden: bool,
}

/// A removed person whose company was not removed with them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RemovedContact {
    /// Their id, which a restore gives them back.
    pub id: Uuid,
    /// Their name.
    pub name: Option<String>,
    /// Their primary address.
    pub email: Option<String>,
    /// The company they were under, which stayed.
    pub company_id: Option<Uuid>,
    /// Whether they were archived.
    pub hidden: bool,
}

/// One removal with the records it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecordRemovalDetail {
    /// The removal.
    pub removal: RecordRemoval,
    /// Its companies, by name, at most [`TRASH_DETAIL_LIMIT`].
    pub companies: Vec<RemovedCompany>,
    /// Its people outside those companies, by name, at most
    /// [`TRASH_DETAIL_LIMIT`].
    pub contacts: Vec<RemovedContact>,
}

/// A record to restore. A company comes back with its people in the
/// removal, and a person whose company is in the removal with that company.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RemovedRecord {
    /// A company.
    Company {
        /// Its id.
        id: Uuid,
    },
    /// A person.
    Contact {
        /// Their id.
        id: Uuid,
    },
}

/// What to restore from one removal.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RestoreRequest {
    /// The records to restore; every record of the removal when absent.
    #[serde(default)]
    pub records: Option<Vec<RemovedRecord>>,
}

/// The most records one restore may name. Restore all has no limit.
pub const MAX_RESTORE_RECORDS: usize = 500;

/// What a restore did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RestoreOutcome {
    /// Companies back in CRM.
    pub restored_companies: Vec<Uuid>,
    /// People back in CRM.
    pub restored_contacts: Vec<Uuid>,
    /// Companies left out because a company in CRM has their domain now.
    /// A mailbox removal's leave the Trash with their people; a deletion's
    /// stay in it.
    pub skipped_companies: u32,
    /// People left out because someone in CRM has their address now, or
    /// because their company was.
    pub skipped_contacts: u32,
    /// Companies still in the Trash.
    pub remaining_companies: u32,
    /// People still in the Trash.
    pub remaining_contacts: u32,
    /// Each record left out, and why.
    pub conflicts: Vec<RestoreConflict>,
}

/// A record a restore left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RestoreConflict {
    /// The record.
    pub record: RemovedRecord,
    /// Why it stayed out.
    pub reason: RestoreConflictReason,
}

/// Why a restore left a record out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RestoreConflictReason {
    /// A company in CRM has one of the company's domains now.
    DomainInUse,
    /// Someone in CRM has one of the person's addresses now.
    AddressInUse,
    /// The person's company stayed out.
    CompanyLeftOut,
}

/// Why a removal, a Trash read or a restore was refused.
#[derive(Debug, thiserror::Error)]
pub enum RemovalError {
    /// The caller may not act on this mailbox or removal.
    #[error("only team admins and owners can do this for someone else's mailbox")]
    PermissionRequired,
    /// The team's CRM settings let only this role and above delete records,
    /// and restore deleted ones.
    #[error("{}", match .0 {
        CrmPermissionRole::Admin => "only team admins and owners can delete records",
        CrmPermissionRole::Owner => "only team owners can delete records",
    })]
    DeletionPermissionRequired(CrmPermissionRole),
    /// A program asked to delete records: only the person may, once they have
    /// seen what goes.
    #[error("a program can't delete companies and people")]
    ConfirmationRequired,
    /// A record to delete is not in CRM, or not one the caller can see.
    #[error("a company or person to delete is not in CRM")]
    RecordsUnavailable,
    /// The records and the companies' people are more than one deletion takes.
    #[error(
        "this would delete more than {} companies and people; delete fewer companies at a time",
        deletion::MAX_DELETE_CASCADE
    )]
    DeletionTooLarge,
    /// The mailbox is not one the team's CRM knows.
    #[error("this mailbox has not shared with the team's CRM")]
    MailboxUnavailable,
    /// The caller's own mailbox still shares; stop sharing first.
    #[error("this mailbox still shares with the team's CRM; stop sharing first")]
    StillSharing,
    /// What the mailbox added changed since the preview; review again.
    #[error("what this mailbox added changed since the review; review it again")]
    PreviewStale,
    /// The request key was used for another removal.
    #[error("this request key was used for a different removal")]
    RequestReused,
    /// The removal is gone, already restored, or not the caller's.
    #[error("this removal is not in the Trash")]
    RemovalUnavailable,
    /// The request is malformed.
    #[error("{0}")]
    Invalid(String),
    /// Storage or CRM availability failed.
    #[error(transparent)]
    Crm(#[from] CrmError),
}

impl RemovalError {
    /// The stable code clients and agents branch on.
    pub fn code(&self) -> &'static str {
        match self {
            Self::PermissionRequired => "removal_permission_required",
            Self::DeletionPermissionRequired(_) => "deletion_permission_required",
            Self::ConfirmationRequired => "confirmation_required",
            Self::RecordsUnavailable => "records_unavailable",
            Self::DeletionTooLarge => "deletion_too_large",
            Self::MailboxUnavailable => "mailbox_unavailable",
            Self::StillSharing => "mailbox_still_sharing",
            Self::PreviewStale => "removal_preview_stale",
            Self::RequestReused => "removal_request_reused",
            Self::RemovalUnavailable => "removal_unavailable",
            Self::Invalid(_) => "invalid_request",
            Self::Crm(CrmError::AccessDenied) => "crm_access_denied",
            Self::Crm(CrmError::Contended) => "contended",
            Self::Crm(CrmError::BlocksConnectedMailbox(_)) => "blocks_connected_mailbox",
            Self::Crm(_) => "storage_error",
        }
    }
}
