//! The receipts of another CRM's import create requests
//! (`crm_import_requests`). An import sends every create with a request id
//! derived from the team, the source and the object's ledger key, so the same
//! object in the same team always asks with the same request. A request is
//! reserved first, naming the record id it makes; the record's own transaction
//! stamps it made, and it is completed once the whole create is done. A retry
//! after a lost answer, or a teammate taking over a stopped write, gets back
//! the record the first create made (its merge survivor, if it was merged
//! away), and one deleted after it was made is reported unavailable, never
//! made again. Receipts never expire.

use uuid::Uuid;

/// One import create request in one team's CRM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImportRequest {
    /// The team whose CRM the request writes.
    pub team_id: Uuid,
    /// The importer's request id, the same for every write of one source
    /// object in this team.
    pub id: Uuid,
}

/// What kind of CRM record an import request makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::AsRefStr, strum::EnumString)]
#[strum(serialize_all = "snake_case")]
pub enum ImportRecordKind {
    /// A company.
    Company,
    /// A contact.
    Contact,
    /// A deal pipeline.
    Pipeline,
    /// An entry (row) of a deal pipeline.
    DealEntry,
}

/// A request's receipt as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportReceipt {
    /// What the request makes.
    pub kind: ImportRecordKind,
    /// The record it makes (a deal entry's row id), chosen when the request
    /// was reserved.
    pub record_id: Uuid,
    /// Whether the record was made: stamped in the transaction that made it.
    pub made: bool,
    /// Whether the create is finished: false while a contact's further
    /// addresses are still being added.
    pub completed: bool,
}

/// Stamps an import request's receipt in the transaction that makes its
/// record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportMark {
    /// The request whose record this transaction makes.
    pub request: ImportRequest,
    /// The record id the request was reserved with: the record this
    /// transaction makes.
    pub record_id: Uuid,
    /// Whether making the record finishes the create.
    pub completed: bool,
    /// The member writing it, whose membership in the request's team and
    /// CRM access are checked again in the transaction that makes the record
    /// and held through its commit; `None` for a team-scoped or internal
    /// caller.
    pub member: Option<String>,
}

/// What an import request made, as the CRM holds it now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportedRecord {
    /// The record, live: the one the request made, or its merge survivor.
    Live {
        /// Its id now.
        id: Uuid,
        /// False when this call made it, true when an earlier call did.
        replayed: bool,
        /// False while the create is unfinished (a contact's further
        /// addresses).
        completed: bool,
    },
    /// The record the request made was deleted (or trashed) since: it is not
    /// made again.
    Unavailable,
}
