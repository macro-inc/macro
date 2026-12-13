//! Record privacy policy. Stored restrictions never depend on rollout flags.

use crate::{
    auth::{CrmCompanyReceipt, CrmContactReceipt},
    model::CrmError,
};
use entity_access_core::models::{EditAccessLevel, EntityAccessAuth, ViewAccessLevel};
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;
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

    /// Decide, for a record its creator chose to keep to themselves, whether
    /// the record they just created as Team is stored private, by the rule
    /// [`Self::change_to`] applies to making it private. A person under a
    /// private company is private through it already, so they stay as they are.
    pub fn private_at_creation(self) -> Result<bool, CrmError> {
        match self.change_to(RecordVisibility::Private) {
            Ok(change) => Ok(change == Some(VisibilityChange::TeamToPrivate)),
            Err(CrmError::PrivateRecordRefused(PrivateRecordEligibility::Inherited)) => Ok(false),
            Err(error) => Err(error),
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

/// A record's facts after a visibility change, and whether it changed: a
/// repeat of the current visibility changes nothing.
#[derive(Debug, Clone, Copy)]
pub struct VisibilitySet {
    /// The facts read after the change.
    pub facts: RecordVisibilityFacts,
    /// Whether the record's visibility changed.
    pub changed: bool,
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
    ) -> impl Future<Output = Result<Option<VisibilitySet>, CrmError>> + Send;
    /// [`Self::set_company_visibility`] for a person.
    fn set_contact_visibility(
        &self,
        team: Uuid,
        contact: Uuid,
        actor: &str,
        to: RecordVisibility,
    ) -> impl Future<Output = Result<Option<VisibilitySet>, CrmError>> + Send;
    /// Up to `limit` ids of `company`'s Team people after `after` in id
    /// order: the people whose visibility follows the company's, as its
    /// viewers saw them. A person archived on their own at a company that
    /// isn't archived is left out, since plain members never saw them.
    fn company_people_page(
        &self,
        team: Uuid,
        company: Uuid,
        after: Option<Uuid>,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<Uuid>, CrmError>> + Send;
}

/// Per-user rollout gate. It never grants access to a stored private record.
/// `async_trait` lets the CRM service hold it as `Arc<dyn PrivateRecordsGate>`.
#[async_trait::async_trait]
pub trait PrivateRecordsGate: std::fmt::Debug + Send + Sync {
    /// A missing flag refuses authoring. A flag that couldn't be read is
    /// neither on nor off: [`CrmError::PrivateRecordsAvailabilityUnknown`], so
    /// the caller can try again.
    async fn enabled_for(&self, actor: MacroUserIdStr<'_>) -> Result<bool, CrmError>;
}

/// An absent gate keeps authoring off.
#[async_trait::async_trait]
impl PrivateRecordsGate for Option<Arc<dyn PrivateRecordsGate>> {
    async fn enabled_for(&self, actor: MacroUserIdStr<'_>) -> Result<bool, CrmError> {
        match self {
            Some(gate) => gate.enabled_for(actor).await,
            None => Ok(false),
        }
    }
}

/// The caller who may change a record's visibility: a person's own session,
/// never a bot or a program acting with their access (an agent, a routine or
/// an artifact's page), with private records on for them. Every route that
/// makes a Team record private, moving a person under a private company
/// included, starts here and then checks [`RecordVisibilityFacts::change_to`].
pub async fn authoring_actor<'a, G: PrivateRecordsGate + ?Sized>(
    gate: &G,
    auth: &'a EntityAccessAuth,
) -> Result<MacroUserIdStr<'a>, CrmError> {
    let actor = actor(auth)?;
    if agent_attribution::context::by_program() || !gate.enabled_for(actor.clone()).await? {
        return Err(CrmError::PrivateRecordsUnavailable);
    }
    Ok(actor)
}

/// Whether [`authoring_actor`] accepts the caller, for a write that needs it
/// only when it changes who sees a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibilityAuthority {
    /// The caller may change who sees a record.
    Granted,
    /// Private records are off for the caller, or a program asked.
    Refused,
    /// The rollout couldn't be read; the same request can be sent again.
    Unknown,
}

impl VisibilityAuthority {
    /// The caller's authority; a credential that isn't a session is refused.
    pub async fn of<G: PrivateRecordsGate + ?Sized>(gate: &G, auth: &EntityAccessAuth) -> Self {
        match authoring_actor(gate, auth).await {
            Ok(_) => Self::Granted,
            Err(CrmError::PrivateRecordsAvailabilityUnknown) => Self::Unknown,
            Err(_) => Self::Refused,
        }
    }

    /// Whether the caller may change who sees a record.
    pub fn granted(self) -> bool {
        self == Self::Granted
    }

    /// A write refused for want of authority the rollout couldn't confirm
    /// asks for a retry instead.
    pub fn refusal(self, error: CrmError) -> CrmError {
        match (self, error) {
            (Self::Unknown, CrmError::PrivateRecordsUnavailable) => {
                CrmError::PrivateRecordsAvailabilityUnknown
            }
            (_, error) => error,
        }
    }

    /// For a read that reports whether the caller may change visibility.
    fn answer(self) -> Result<bool, CrmError> {
        match self {
            Self::Granted => Ok(true),
            Self::Refused => Ok(false),
            Self::Unknown => Err(CrmError::PrivateRecordsAvailabilityUnknown),
        }
    }
}

/// An authorized inspection of the state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordVisibilityView {
    /// Effective state, including a private company.
    pub visibility: RecordVisibility,
    /// Ownership policy, only for a caller who may change visibility
    /// (`authoring`): it rests on records and mail the caller may not see.
    pub eligibility: Option<PrivateRecordEligibility>,
    /// Whether the caller may change any record's visibility: their own
    /// session, with private records on for them.
    pub authoring: bool,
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

fn view(facts: RecordVisibilityFacts, authoring: bool) -> RecordVisibilityView {
    RecordVisibilityView {
        visibility: if facts.private || facts.inherited_private {
            RecordVisibility::Private
        } else {
            RecordVisibility::Team
        },
        eligibility: authoring.then(|| facts.eligibility()),
        authoring,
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
        Ok(view(facts, self.authoring(access.receipt().auth()).await?))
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
        Ok(view(facts, self.authoring(access.receipt().auth()).await?))
    }

    async fn authoring(&self, auth: &EntityAccessAuth) -> Result<bool, CrmError> {
        VisibilityAuthority::of(&self.gate, auth).await.answer()
    }

    /// Make a company private or Team again, for the person whose own session
    /// asks, with private records on for them. `before` runs once they may,
    /// ahead of the write, and its answer comes back only if the visibility
    /// changed.
    #[tracing::instrument(name = "crm.company_visibility.set", skip_all, fields(changed = tracing::field::Empty), err)]
    pub async fn set_company<T>(
        &self,
        access: &CrmCompanyReceipt<EditAccessLevel>,
        to: RecordVisibility,
        before: impl Future<Output = T>,
    ) -> Result<(RecordVisibilityView, Option<T>), CrmError> {
        let actor = authoring_actor(&self.gate, access.receipt().auth()).await?;
        let company = access.company_id()?;
        let before = before.await;
        let set = self
            .repository
            .set_company_visibility(access.team_id(), company, actor.as_ref(), to)
            .await?
            .ok_or(CrmError::CompanyNotFoundForTeam)?;
        tracing::Span::current().record("changed", set.changed);
        Ok((view(set.facts, true), set.changed.then_some(before)))
    }

    /// [`Self::set_company`] for a person; a private company's people follow it.
    #[tracing::instrument(name = "crm.contact_visibility.set", skip_all, fields(changed = tracing::field::Empty), err)]
    pub async fn set_contact<T>(
        &self,
        access: &CrmContactReceipt<EditAccessLevel>,
        to: RecordVisibility,
        before: impl Future<Output = T>,
    ) -> Result<(RecordVisibilityView, Option<T>), CrmError> {
        let actor = authoring_actor(&self.gate, access.receipt().auth()).await?;
        let contact = access.contact_id()?;
        let before = before.await;
        let set = self
            .repository
            .set_contact_visibility(access.team_id(), contact, actor.as_ref(), to)
            .await?
            .ok_or(CrmError::ContactNotFoundForTeam)?;
        tracing::Span::current().record("changed", set.changed);
        Ok((view(set.facts, true), set.changed.then_some(before)))
    }
}

/// What the visibility routes call.
pub trait RecordVisibilityApi: Send + Sync + 'static {
    /// A company's visibility, and whether the caller could make it private.
    fn company_visibility(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<RecordVisibilityView, CrmError>> + Send;
    /// [`Self::company_visibility`] for a person.
    fn contact_visibility(
        &self,
        access: &CrmContactReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<RecordVisibilityView, CrmError>> + Send;
    /// Make a company private or Team again; its people follow it.
    fn set_company_visibility(
        &self,
        access: &CrmCompanyReceipt<EditAccessLevel>,
        to: RecordVisibility,
    ) -> impl Future<Output = Result<RecordVisibilityView, CrmError>> + Send;
    /// [`Self::set_company_visibility`] for a person.
    fn set_contact_visibility(
        &self,
        access: &CrmContactReceipt<EditAccessLevel>,
        to: RecordVisibility,
    ) -> impl Future<Output = Result<RecordVisibilityView, CrmError>> + Send;
}
