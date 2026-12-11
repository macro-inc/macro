//! A CRM deletion review: the companies and people an agent asks to delete,
//! counted as the person who decides, who approves it in its card. The
//! deletion then runs as that person, and is counted again instead when the
//! records changed since.
use macro_uuid::Uuid;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The most records one deletion may name; a company's people go with it
/// and do not count.
pub const MAX_CRM_DELETION_RECORDS: usize = 500;

/// A company or person to delete.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, specta::Type,
)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum CrmDeletionRecord {
    /// A company, which takes its people.
    Company {
        /// The company's id.
        #[specta(type = String)]
        id: Uuid,
    },
    /// A person.
    Contact {
        /// The person's id.
        #[specta(type = String)]
        id: Uuid,
    },
}

/// One to [`MAX_CRM_DELETION_RECORDS`] companies and people, each named once.
#[nutype::nutype(
    validate(predicate = |records| (1..=MAX_CRM_DELETION_RECORDS).contains(&records.len())
        && records.iter().collect::<std::collections::HashSet<_>>().len() == records.len()),
    derive(Debug, Clone, AsRef, Serialize, Deserialize),
    derive_unchecked(JsonSchema, specta::Type)
)]
pub struct CrmDeletionRecords(Vec<CrmDeletionRecord>);

/// What an agent asks to delete. The person sees the counts in the card and
/// approves; nothing is deleted before that.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CrmDeletionRequest {
    /// The companies and people to delete, 1–500, each once.
    pub records: CrmDeletionRecords,
    /// Whether to block mail from the companies' domains so email sync does
    /// not add them again. Omit it to start checked only when email sync
    /// added one of the companies; the person can change it in the card.
    #[serde(default)]
    pub block_domains: Option<bool>,
}

/// What deleting the records takes, counted as the person who decides.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CrmDeletionPreview {
    /// Companies that go.
    pub companies: u32,
    /// People that go, the companies' people included.
    pub contacts: u32,
    /// Pipelines with an entry for one of them.
    pub pipelines: u32,
    /// Records with a discussion, which goes to the Trash with them.
    pub discussions: u32,
    /// The companies' domains mail can be blocked from.
    pub domains: Vec<String>,
    /// Companies email sync added rather than a person.
    pub synced_companies: u32,
    /// What the deletion must match; it is refused when the records changed.
    pub revision: String,
}

impl CrmDeletionPreview {
    /// Mail sync added a company, so it would add it again unless blocked.
    pub fn blocks_by_default(&self) -> bool {
        self.synced_companies > 0 && !self.domains.is_empty()
    }
}

/// A CRM deletion awaiting its person's decision. The server fills in the
/// counts and request key; the person chooses only whether to block mail.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CrmDeletionDraft {
    /// The records the agent named.
    pub records: Vec<CrmDeletionRecord>,
    /// The counts, once taken as the person who decides.
    pub preview: Option<CrmDeletionPreview>,
    /// Whether to block mail from the preview's domains, as the person (or
    /// the agent) chose; unset follows the counts.
    pub block_domains: Option<bool>,
    /// Sent with the deletion, so a retry after a lost answer finds the
    /// first deletion instead of deleting twice.
    #[specta(type = Option<String>)]
    pub request_key: Option<Uuid>,
    /// The last approval went unanswered. Approving again replays it under
    /// the same key, so the mail-block choice holds until new counts.
    #[serde(default)]
    pub unconfirmed: bool,
}

impl From<CrmDeletionRequest> for CrmDeletionDraft {
    fn from(request: CrmDeletionRequest) -> Self {
        Self {
            records: request.records.into_inner(),
            preview: None,
            block_domains: request.block_domains,
            request_key: None,
            unconfirmed: false,
        }
    }
}

impl CrmDeletionDraft {
    /// This draft counted as `preview`, with a fresh request key; the
    /// mail-block choice stays.
    pub fn counted(&self, preview: CrmDeletionPreview) -> Self {
        Self {
            records: self.records.clone(),
            block_domains: self.block_domains,
            preview: Some(preview),
            request_key: Some(macro_uuid::generate_uuid_v7()),
            unconfirmed: false,
        }
    }

    /// Whether the deletion blocks mail: as chosen, or else when email sync
    /// added one of the companies.
    pub fn blocks_domains(&self) -> bool {
        self.block_domains.unwrap_or_else(|| {
            self.preview
                .as_ref()
                .is_some_and(CrmDeletionPreview::blocks_by_default)
        })
    }
}

/// The person's choice in a deletion's card.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CrmDeletionChoice {
    /// Block mail from the preview's domains.
    pub block_domains: bool,
}

/// What an approved deletion did.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CrmDeletionResult {
    /// The deletion in the CRM Trash.
    #[specta(type = String)]
    pub removal_id: Uuid,
    /// The companies deleted.
    #[specta(type = Vec<String>)]
    pub companies: Vec<Uuid>,
    /// The people deleted, the companies' people included.
    #[specta(type = Vec<String>)]
    pub contacts: Vec<Uuid>,
    /// Domains it blocked mail from.
    pub blocked_domains: Vec<String>,
}

/// How an approved deletion went: done, counted again because its records
/// changed since, or unanswered; the last two wait for the person again.
#[derive(Debug)]
pub enum CrmDeletionAttempt {
    /// The records went to the Trash.
    Deleted(CrmDeletionResult),
    /// Nothing was deleted: the records changed, and these are the new counts.
    Changed(Box<CrmDeletionDraft>),
    /// The CRM didn't answer, so the deletion may have gone through.
    Unconfirmed,
}
