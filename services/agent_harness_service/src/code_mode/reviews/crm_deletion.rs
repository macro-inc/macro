//! An agent's CRM deletion review, counted and deleted as the person who
//! decides: the card shows only records they can see, and the Trash lists
//! them as having deleted it.
use agent_code_mode_core::CodeModeError;
use agent_code_mode_core::reviews::{
    CrmDeletionAttempt, CrmDeletionDraft, CrmDeletionPreview, CrmDeletionRecord, CrmDeletionResult,
    ReviewRecord,
};
use async_trait::async_trait;
use crm_core::auth::CrmTeamReceipt;
use crm_core::mailbox_removal::deletion::{DELETION_FLAG, DeletionCommand, DeletionPreview};
use crm_core::mailbox_removal::service::MailboxRemovals;
use crm_core::mailbox_removal::{RemovalError, RemovedRecord};
use crm_core::model::CrmPermissionRole;
use entity_access_core::models::{AccessError, MemberTeamRole};
use entity_access_core::ports::EntityAccessService;
use feature_flags_core::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument as _;

#[cfg(test)]
mod test;

/// Counts and deletes a reviewed deletion's records as its person.
#[async_trait]
pub trait CrmDeletionReviews: Send + Sync {
    /// Count a new review's records as its person, before it is saved.
    async fn count(
        &self,
        record: &ReviewRecord,
        draft: &CrmDeletionDraft,
    ) -> Result<CrmDeletionDraft, CodeModeError>;

    /// Delete an approved review's records as its person, or count them again
    /// when they changed since.
    async fn delete(
        &self,
        person: &MacroUserIdStr<'static>,
        record: &ReviewRecord,
        draft: &CrmDeletionDraft,
    ) -> Result<CrmDeletionAttempt, CodeModeError>;
}

/// Deletion reviews over the CRM's removals, the person's team membership
/// and the rollout flag.
pub struct CrmDeletions<M, E, F> {
    pub removals: M,
    pub access: E,
    pub flags: F,
}

/// Why records can't be counted or deleted.
#[derive(Debug)]
enum Refusal {
    /// The rollout flag is off for the person.
    NotRolledOut,
    /// The rollout flag could not be read.
    FlagUnknown,
    /// The person is not in a team.
    NoTeam,
    /// The CRM refused.
    Removal(RemovalError),
    /// Team membership could not be read.
    AccessUnavailable,
}

impl From<RemovalError> for Refusal {
    fn from(error: RemovalError) -> Self {
        Self::Removal(error)
    }
}

fn role_phrase(role: CrmPermissionRole) -> &'static str {
    match role {
        CrmPermissionRole::Admin => "admins and owners",
        CrmPermissionRole::Owner => "owners",
    }
}

/// What the agent reads when a review is refused before it is saved.
fn presentation_refusal(refusal: Refusal) -> CodeModeError {
    let reason = match refusal {
        Refusal::NotRolledOut => "Deleting CRM companies and people isn't turned on for this account yet, so nothing was presented. Tell the user plainly.".to_owned(),
        Refusal::FlagUnknown | Refusal::AccessUnavailable => "Couldn't check whether this account can delete CRM records, so nothing was presented. Try again.".to_owned(),
        Refusal::NoTeam | Refusal::Removal(RemovalError::PermissionRequired) => "The user isn't in a team, so there is no CRM to delete from.".to_owned(),
        Refusal::Removal(RemovalError::DeletionPermissionRequired(role)) => format!(
            "The user's role can't delete CRM companies and people: their team lets only {} delete. Nothing was presented; tell them who can.",
            role_phrase(role)
        ),
        // Names no record: one may be a teammate's private record.
        Refusal::Removal(RemovalError::RecordsUnavailable) => "A company or person named is already deleted or isn't one the user can see, so nothing was presented. Look the records up again as the user and present only those.".to_owned(),
        Refusal::Removal(RemovalError::DeletionTooLarge) => format!(
            "That deletes more than {} companies and people at once, so nothing was presented. Present fewer companies at a time.",
            crm_core::mailbox_removal::deletion::MAX_DELETE_CASCADE
        ),
        Refusal::Removal(RemovalError::Invalid(reason)) => reason,
        Refusal::Removal(error) => {
            tracing::warn!(error = ?error, "could not count a CRM deletion review");
            "Couldn't count what this deletes, so nothing was presented. Try again.".to_owned()
        }
    };
    CodeModeError::Invalid(reason)
}

/// What the person reads in the card, and the agent in the refused outcome,
/// when an approval deleted nothing. Delete's own messages.
fn approval_refusal(refusal: Refusal, counting: bool) -> CodeModeError {
    let reason = match refusal {
        Refusal::NotRolledOut => {
            "Deleting companies and people isn't turned on for this account, so nothing was deleted."
        }
        Refusal::NoTeam | Refusal::Removal(RemovalError::PermissionRequired) => {
            "You're not in a team, so nothing was deleted."
        }
        Refusal::Removal(RemovalError::DeletionPermissionRequired(_)) => {
            "Your role can't delete companies and people here."
        }
        Refusal::Removal(RemovalError::RecordsUnavailable) => {
            "These were already deleted, or you can't see them."
        }
        Refusal::Removal(RemovalError::DeletionTooLarge) => "That's too many to delete at once.",
        Refusal::FlagUnknown | Refusal::AccessUnavailable => "Couldn't delete. Try again.",
        refusal if counting => {
            tracing::warn!(refusal = ?refusal, "could not count a CRM deletion again");
            "Couldn't check what this deletes. Try again."
        }
        refusal => {
            tracing::warn!(refusal = ?refusal, "a CRM deletion was refused");
            "Couldn't delete. Try again."
        }
    };
    CodeModeError::NotApprovable(reason.into())
}

fn removed_record(record: &CrmDeletionRecord) -> RemovedRecord {
    match *record {
        CrmDeletionRecord::Company { id } => RemovedRecord::Company { id },
        CrmDeletionRecord::Contact { id } => RemovedRecord::Contact { id },
    }
}

fn counts(preview: DeletionPreview) -> CrmDeletionPreview {
    CrmDeletionPreview {
        companies: preview.companies,
        contacts: preview.contacts,
        pipelines: preview.pipelines,
        discussions: preview.discussions,
        domains: preview.domains,
        synced_companies: preview.synced_companies,
        revision: preview.revision,
    }
}

impl<M, E, F> CrmDeletions<M, E, F>
where
    M: MailboxRemovals + Send + Sync,
    E: EntityAccessService,
    F: FeatureFlags,
{
    /// The person's CRM team, once deleting is rolled out to them.
    async fn team(
        &self,
        person: &MacroUserIdStr<'static>,
    ) -> Result<CrmTeamReceipt<MemberTeamRole>, Refusal> {
        match self.flags.load(person).await {
            Ok(flags) if flags.is_enabled(DELETION_FLAG) => {}
            Ok(_) => return Err(Refusal::NotRolledOut),
            Err(error) => {
                tracing::warn!(error = ?error, "failed to load the CRM deletion flag");
                return Err(Refusal::FlagUnknown);
            }
        }
        CrmTeamReceipt::for_user(&self.access, person.clone())
            .await
            .map_err(|error| match error {
                AccessError::Unauthorized | AccessError::UnauthorizedWithMessage(_) => {
                    Refusal::NoTeam
                }
                error => {
                    tracing::warn!(error = ?error, "could not read the user's team");
                    Refusal::AccessUnavailable
                }
            })
    }

    async fn preview(
        &self,
        person: &MacroUserIdStr<'static>,
        draft: &CrmDeletionDraft,
    ) -> Result<CrmDeletionDraft, Refusal> {
        let team = self.team(person).await?;
        let records: Vec<_> = draft.records.iter().map(removed_record).collect();
        let preview = self.removals.preview_deletion(&team, &records).await?;
        Ok(draft.counted(counts(preview)))
    }

    async fn delete_counted(
        &self,
        person: &MacroUserIdStr<'static>,
        record: &ReviewRecord,
        draft: &CrmDeletionDraft,
    ) -> Result<CrmDeletionAttempt, CodeModeError> {
        let (Some(preview), Some(request_key)) = (&draft.preview, draft.request_key) else {
            return Err(CodeModeError::Invalid(
                "These records haven't been counted yet.".into(),
            ));
        };
        let span = tracing::Span::current();
        let team = self.team(person).await.map_err(|refusal| {
            span.record("outcome", "refused");
            approval_refusal(refusal, false)
        })?;
        let command = DeletionCommand {
            records: draft.records.iter().map(removed_record).collect(),
            revision: preview.revision.clone(),
            request_key,
            block_domains: draft.blocks_domains(),
        };
        match self.removals.delete(&team, &command).await {
            Ok(outcome) => {
                span.record("outcome", "deleted");
                span.record("removal_id", tracing::field::display(outcome.removal_id));
                Ok(CrmDeletionAttempt::Deleted(CrmDeletionResult {
                    removal_id: outcome.removal_id,
                    companies: outcome.companies,
                    contacts: outcome.contacts,
                    blocked_domains: outcome.blocked_domains,
                }))
            }
            Err(RemovalError::PreviewStale) => {
                span.record("outcome", "changed");
                let recount = tracing::info_span!(
                    "crm.deletion_review",
                    phase = "recount",
                    review_id = %record.id.0,
                    session_id = %record.session_id,
                    records = draft.records.len(),
                    outcome = tracing::field::Empty,
                );
                async {
                    let recounted = self
                        .preview(person, draft)
                        .await
                        .map_err(|refusal| approval_refusal(refusal, true));
                    tracing::Span::current().record(
                        "outcome",
                        if recounted.is_ok() {
                            "counted"
                        } else {
                            "refused"
                        },
                    );
                    recounted.map(|draft| CrmDeletionAttempt::Changed(Box::new(draft)))
                }
                .instrument(recount)
                .await
            }
            // The CRM may have deleted before failing to answer.
            Err(RemovalError::Crm(error)) => {
                tracing::warn!(error = ?error, "a CRM deletion's outcome is unconfirmed");
                span.record("outcome", "unconfirmed");
                Ok(CrmDeletionAttempt::Unconfirmed)
            }
            Err(error) => {
                span.record("outcome", "refused");
                Err(approval_refusal(Refusal::Removal(error), false))
            }
        }
    }
}

#[async_trait]
impl<M, E, F> CrmDeletionReviews for CrmDeletions<M, E, F>
where
    M: MailboxRemovals + Send + Sync,
    E: EntityAccessService,
    F: FeatureFlags,
{
    #[tracing::instrument(
        name = "crm.deletion_review",
        skip_all,
        fields(
            phase = "present",
            review_id = %record.id.0,
            session_id = %record.session_id,
            records = draft.records.len(),
            outcome = tracing::field::Empty,
        )
    )]
    async fn count(
        &self,
        record: &ReviewRecord,
        draft: &CrmDeletionDraft,
    ) -> Result<CrmDeletionDraft, CodeModeError> {
        let counted = self
            .preview(&record.acting_user, draft)
            .await
            .map_err(presentation_refusal);
        tracing::Span::current().record(
            "outcome",
            if counted.is_ok() {
                "counted"
            } else {
                "refused"
            },
        );
        counted
    }

    #[tracing::instrument(
        name = "crm.deletion_review",
        skip_all,
        fields(
            phase = "approve",
            review_id = %record.id.0,
            session_id = %record.session_id,
            records = draft.records.len(),
            block_domains = draft.blocks_domains(),
            outcome = tracing::field::Empty,
            removal_id = tracing::field::Empty,
        )
    )]
    async fn delete(
        &self,
        person: &MacroUserIdStr<'static>,
        record: &ReviewRecord,
        draft: &CrmDeletionDraft,
    ) -> Result<CrmDeletionAttempt, CodeModeError> {
        self.delete_counted(person, record, draft).await
    }
}
