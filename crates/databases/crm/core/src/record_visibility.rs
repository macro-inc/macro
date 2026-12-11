//! Record privacy policy. Stored restrictions never depend on rollout flags.

use crate::{
    auth::{CrmCompanyReceipt, CrmContactReceipt},
    model::CrmError,
};
use entity_access_core::models::{EditAccessLevel, EntityAccessAuth, ViewAccessLevel};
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

impl PrivateRecordEligibility {
    /// Why a record can't be made private, naming no one else involved.
    pub fn refusal(self) -> &'static str {
        match self {
            PrivateRecordEligibility::Eligible => "this record can be made private",
            PrivateRecordEligibility::Inherited => "this person's company decides who sees them",
            PrivateRecordEligibility::SharedWithOthers => {
                "teammates' email or private people are part of this record"
            }
            PrivateRecordEligibility::NoOwnershipEvidence => {
                "only whoever added this record, or whose email it came from, can make it private"
            }
        }
    }
}

/// A change of visibility the policy allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibilityChange {
    /// The record leaves every teammate's view.
    TeamToPrivate,
    /// The owner shares the record with the team again.
    PrivateToTeam,
}

impl RecordVisibilityFacts {
    /// Decide a change to `to` from facts read under the team's privacy locks:
    /// `None` when the record already has it. Making a record private needs
    /// [`PrivateRecordEligibility::Eligible`]; making it Team again, its owner.
    pub fn change_to(self, to: RecordVisibility) -> Result<Option<VisibilityChange>, CrmError> {
        if self.inherited_private {
            return Err(CrmError::PrivateRecordRefused(
                PrivateRecordEligibility::Inherited,
            ));
        }
        match (to, self.private) {
            (RecordVisibility::Private, true) | (RecordVisibility::Team, false) => Ok(None),
            (RecordVisibility::Private, false) => match self.eligibility() {
                PrivateRecordEligibility::Eligible => Ok(Some(VisibilityChange::TeamToPrivate)),
                refused => Err(CrmError::PrivateRecordRefused(refused)),
            },
            (RecordVisibility::Team, true) if self.is_owner => {
                Ok(Some(VisibilityChange::PrivateToTeam))
            }
            // Only its owner reads a private record.
            (RecordVisibility::Team, true) => Err(CrmError::AccessDenied),
        }
    }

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

/// Fresh facts for a visibility decision, and the change it allows.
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
    /// Set a company's visibility in one transaction under the team's privacy
    /// locks, as [`RecordVisibilityFacts::change_to`] decides on facts read
    /// there. Making it private retires teammates' caches and marks the Trash
    /// copies of its people. Returns the facts after, or nothing when the
    /// actor can't see the company.
    fn set_company_visibility(
        &self,
        team: Uuid,
        company: Uuid,
        actor: &str,
        to: RecordVisibility,
    ) -> impl Future<Output = Result<Option<RecordVisibilityFacts>, CrmError>> + Send;
    /// [`Self::set_company_visibility`] for a person.
    fn set_contact_visibility(
        &self,
        team: Uuid,
        contact: Uuid,
        actor: &str,
        to: RecordVisibility,
    ) -> impl Future<Output = Result<Option<RecordVisibilityFacts>, CrmError>> + Send;
}

/// Per-user rollout gate. It never grants access to a stored private record.
/// `async_trait` lets the CRM service hold it as `Arc<dyn PrivateRecordsGate>`.
#[async_trait::async_trait]
pub trait PrivateRecordsGate: std::fmt::Debug + Send + Sync {
    /// A missing or unavailable flag refuses authoring.
    async fn enabled_for(&self, actor: MacroUserIdStr<'_>) -> bool;
}

/// The caller who may change a record's visibility: a person's own session,
/// never a scoped agent, with private records on for them. Every route that
/// makes a Team record private, moving a person under a private company
/// included, starts here and then checks [`RecordVisibilityFacts::change_to`].
pub async fn authoring_actor<'a, G: PrivateRecordsGate + ?Sized>(
    gate: &G,
    auth: &'a EntityAccessAuth,
) -> Result<MacroUserIdStr<'a>, CrmError> {
    let actor = actor(auth)?;
    if !gate.enabled_for(actor.clone()).await {
        return Err(CrmError::PrivateRecordsUnavailable);
    }
    Ok(actor)
}

/// An authorized inspection of the state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordVisibilityView {
    /// Effective state, including a private company.
    pub visibility: RecordVisibility,
    /// Ownership policy independently of whether authoring has shipped.
    pub eligibility: PrivateRecordEligibility,
}

/// The domain boundary for reading and changing a record's visibility.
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
    /// Compose storage and rollout; callers cannot bypass the rollout gate.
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

    /// Make a company private or Team again, for the person whose own session
    /// asks, with private records on for them.
    #[tracing::instrument(name = "crm.company_visibility.set", skip_all, err)]
    pub async fn set_company(
        &self,
        access: &CrmCompanyReceipt<EditAccessLevel>,
        to: RecordVisibility,
    ) -> Result<RecordVisibilityView, CrmError> {
        let actor = authoring_actor(&self.gate, access.receipt().auth()).await?;
        let facts = self
            .repository
            .set_company_visibility(access.team_id(), access.company_id()?, actor.as_ref(), to)
            .await?
            .ok_or(CrmError::CompanyNotFoundForTeam)?;
        Ok(view(facts))
    }

    /// [`Self::set_company`] for a person; a private company's people follow it.
    #[tracing::instrument(name = "crm.contact_visibility.set", skip_all, err)]
    pub async fn set_contact(
        &self,
        access: &CrmContactReceipt<EditAccessLevel>,
        to: RecordVisibility,
    ) -> Result<RecordVisibilityView, CrmError> {
        let actor = authoring_actor(&self.gate, access.receipt().auth()).await?;
        let facts = self
            .repository
            .set_contact_visibility(access.team_id(), access.contact_id()?, actor.as_ref(), to)
            .await?
            .ok_or(CrmError::ContactNotFoundForTeam)?;
        Ok(view(facts))
    }
}
