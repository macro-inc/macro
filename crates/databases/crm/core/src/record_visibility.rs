//! Record privacy policy. Stored restrictions never depend on rollout flags.

use crate::{
    auth::{CrmCompanyReceipt, CrmContactReceipt},
    model::CrmError,
};
use entity_access_core::models::{EntityAccessAuth, ViewAccessLevel};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

/// Shared with the web registry. Rollout is restricted to internal users.
pub const PRIVATE_RECORDS_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_CRM_PRIVATE_RECORDS;

/// A record's explicit visibility; a private parent further restricts a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordVisibility {
    /// Every current member with CRM access, subject to archive restrictions.
    Team,
    /// Only the record's owner, subject to current membership and CRM access.
    Private,
}

/// Facts for an already-visible record, read together on the primary database.
#[derive(Debug, Clone, Copy)]
pub struct RecordVisibilityFacts {
    /// The record's explicit setting.
    pub private: bool,
    /// The caller owns the explicit private scope.
    pub is_owner: bool,
    /// Recorded creator attribution matches the caller.
    pub is_creator: bool,
    /// The caller's mailbox contributed to this record.
    pub own_mail: bool,
    /// Another person's mailbox contributed, including a former team member.
    pub other_mail: bool,
    /// A person inherits a private company scope.
    pub inherited_private: bool,
    /// Making the company private would take another member's private person.
    pub other_private_child: bool,
}

/// Why a record can or cannot be made private. No contributor identity leaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivateRecordEligibility {
    /// The caller is the creator or sole contributor, with no conflicting scope.
    Eligible,
    /// Only this person's company can change the inherited private scope.
    Inherited,
    /// Another member contributed mail or owns a private child.
    SharedWithOthers,
    /// No creator attribution or own contributed mail establishes ownership.
    NoOwnershipEvidence,
}

impl RecordVisibilityFacts {
    /// Evaluate ownership without giving admins an exception.
    pub fn eligibility(self) -> PrivateRecordEligibility {
        if self.inherited_private {
            return PrivateRecordEligibility::Inherited;
        }
        if self.other_mail || self.other_private_child {
            return PrivateRecordEligibility::SharedWithOthers;
        }
        if self.is_creator || self.own_mail || (self.private && self.is_owner) {
            return PrivateRecordEligibility::Eligible;
        }
        PrivateRecordEligibility::NoOwnershipEvidence
    }
}

/// Fresh facts for a visibility decision. Neither method mutates the record.
pub trait RecordVisibilityRepository: Send + Sync {
    /// Return nothing if current membership, archive or private scope denies access.
    fn company_visibility(
        &self,
        team: Uuid,
        company: Uuid,
        actor: &str,
    ) -> impl Future<Output = Result<Option<RecordVisibilityFacts>, CrmError>> + Send;
    /// Apply both the person's explicit scope and their parent's scope.
    fn contact_visibility(
        &self,
        team: Uuid,
        contact: Uuid,
        actor: &str,
    ) -> impl Future<Output = Result<Option<RecordVisibilityFacts>, CrmError>> + Send;
}

/// Per-user rollout gate. It never grants access to a stored private record.
pub trait PrivateRecordsGate: Send + Sync {
    /// A missing or unavailable flag refuses authoring.
    fn enabled_for(&self, actor: MacroUserIdStr<'_>) -> impl Future<Output = bool> + Send;
}

/// An authorized inspection of the state, including the staged write barrier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordVisibilityView {
    /// Effective state, including a private company.
    pub visibility: RecordVisibility,
    /// Ownership policy independently of whether authoring has shipped.
    pub eligibility: PrivateRecordEligibility,
}

/// Privacy authoring is unavailable until all readers and lifecycle writers ship.
#[derive(Debug, thiserror::Error)]
pub enum RecordVisibilityError {
    /// The complete privacy rollout is not available for writes.
    #[error("private CRM records are not available")]
    Unavailable,
    /// The authenticated caller or current record state was refused.
    #[error(transparent)]
    Record(#[from] CrmError),
}

/// The domain boundary used by future HTTP and tool adapters.
pub struct RecordVisibilityService<R, G> {
    repository: R,
    gate: G,
}

fn actor(auth: &EntityAccessAuth) -> Result<MacroUserIdStr<'_>, CrmError> {
    match auth {
        EntityAccessAuth::Authenticated(user) => Ok(user.clone()),
        // Scoped agents must not acquire a new way to change sharing.
        _ => Err(CrmError::AccessDenied),
    }
}

fn view(facts: RecordVisibilityFacts) -> RecordVisibilityView {
    RecordVisibilityView {
        visibility: if facts.private || facts.inherited_private {
            RecordVisibility::Private
        } else {
            RecordVisibility::Team
        },
        eligibility: facts.eligibility(),
    }
}

impl<R: RecordVisibilityRepository, G: PrivateRecordsGate> RecordVisibilityService<R, G> {
    /// Compose storage and rollout; callers cannot bypass the staged write barrier.
    pub fn new(repository: R, gate: G) -> Self {
        Self { repository, gate }
    }

    /// Inspect a company using its canonical, authorized id and fresh authority.
    #[tracing::instrument(name = "crm.company_visibility", skip_all, err)]
    pub async fn company(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
    ) -> Result<RecordVisibilityView, CrmError> {
        let actor = actor(access.receipt().auth())?;
        let facts = self
            .repository
            .company_visibility(access.team_id(), access.company_id()?, actor.as_ref())
            .await?
            .ok_or(CrmError::CompanyNotFoundForTeam)?;
        Ok(view(facts))
    }

    /// Inspect a person; their parent never grants broader access to the person.
    #[tracing::instrument(name = "crm.contact_visibility", skip_all, err)]
    pub async fn contact(
        &self,
        access: &CrmContactReceipt<ViewAccessLevel>,
    ) -> Result<RecordVisibilityView, CrmError> {
        let actor = actor(access.receipt().auth())?;
        let facts = self
            .repository
            .contact_visibility(access.team_id(), access.contact_id()?, actor.as_ref())
            .await?
            .ok_or(CrmError::ContactNotFoundForTeam)?;
        Ok(view(facts))
    }

    /// Refuse authoring even with an enabled flag until all privacy paths ship.
    /// This is a server barrier, with no storage mutation port to bypass it.
    #[tracing::instrument(name = "crm.record_visibility.authoring", skip_all, err)]
    pub async fn authorize_change(
        &self,
        auth: &EntityAccessAuth,
    ) -> Result<(), RecordVisibilityError> {
        let actor = actor(auth)?;
        if !self.gate.enabled_for(actor).await {
            return Err(RecordVisibilityError::Unavailable);
        }
        Err(RecordVisibilityError::Unavailable)
    }
}
