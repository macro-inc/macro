//! The removal, deletion and Trash use cases shared by the HTTP routes,
//! GraphQL and the SDK.

use std::{collections::HashSet, sync::Arc};

use entity_access_core::models::MemberTeamRole;
use tracing::Instrument as _;
use uuid::Uuid;

use super::{
    QualifiedRecords, RecordRemoval, RecordRemovalDetail, RemovalCommand, RemovalCommitted,
    RemovalError, RemovalOutcome, RemovalPreview, RemovalScope, RemovedRecord, RestoreOutcome,
    SharedMailbox, TrashedCounts,
    deletion::{
        DeletedCompanyPeople, DeletionCommand, DeletionCommitted, DeletionOutcome, DeletionPreview,
        DeletionSet, MAX_DELETE_RECORDS,
    },
};
use crate::{
    auth::{CrmMemberAccess, CrmTeamReceipt},
    model::CrmError,
    record_changes::{ChangedRecord, RecordChanges, RecordViewers, seen_by_owners},
};

/// Storage for removals and the Trash.
pub trait MailboxRemovalRepository: CrmMemberAccess + Clone + Send + Sync + 'static {
    /// The team members' mailboxes that share, or have shared, with the
    /// team's CRM.
    fn shared_mailboxes(
        &self,
        team_id: Uuid,
    ) -> impl Future<Output = Result<Vec<SharedMailbox>, RemovalError>> + Send;

    /// One of those mailboxes.
    fn shared_mailbox(
        &self,
        team_id: Uuid,
        link_id: Uuid,
    ) -> impl Future<Output = Result<Option<SharedMailbox>, RemovalError>> + Send;

    /// What only the mailbox added, read the way a removal reads it.
    /// `archived_companies` lets archived companies go: only an admin or
    /// owner can lift their exclusion.
    fn qualify(
        &self,
        team_id: Uuid,
        link_id: Uuid,
        archived_companies: bool,
    ) -> impl Future<Output = Result<QualifiedRecords, RemovalError>> + Send;

    /// Stop the mailbox sharing with the team, on an admin's request, and
    /// record it in its owner's sharing history: the id of that entry. None
    /// when it had already stopped, or when the request key already made a
    /// removal: a retry leaves sharing that started again since alone.
    fn stop_sharing(
        &self,
        scope: &RemovalScope,
        mailbox: &SharedMailbox,
        request_key: Uuid,
    ) -> impl Future<Output = Result<Option<Uuid>, RemovalError>> + Send;

    /// The sharing history entry of an admin's stop of the mailbox, while its
    /// owner's sharing has not changed since (a merge that rewrites their
    /// rules is no change): a removal after that stop still owes the owner
    /// word of what it moved to the Trash.
    fn standing_admin_stop(
        &self,
        team_id: Uuid,
        mailbox: &SharedMailbox,
    ) -> impl Future<Output = Result<Option<Uuid>, RemovalError>> + Send;

    /// Remove what only the mailbox added, if it still matches the
    /// command's revision, and keep a copy in the Trash.
    fn remove(
        &self,
        scope: &RemovalScope,
        mailbox: &SharedMailbox,
        command: &RemovalCommand,
    ) -> impl Future<Output = Result<RemovalCommitted, RemovalError>> + Send;

    /// The removal the command's request key already made, when the caller
    /// may see it: an admin or owner, or the mailbox's owner.
    fn replayed_removal(
        &self,
        scope: &RemovalScope,
        command: &RemovalCommand,
    ) -> impl Future<Output = Result<Option<RemovalCommitted>, RemovalError>> + Send;

    /// The team's removals still in the Trash that the caller sees
    /// (`RemovalScope::removed_by_filter`), newest first. A private copy
    /// counts only for its owner and whoever made the removal, and a removal
    /// holding nothing else the caller may see is left out.
    fn removals(
        &self,
        scope: &RemovalScope,
    ) -> impl Future<Output = Result<Vec<RecordRemoval>, RemovalError>> + Send;

    /// One removal with the records the caller may see, as `removals` decides.
    fn removal(
        &self,
        scope: &RemovalScope,
        removal_id: Uuid,
    ) -> impl Future<Output = Result<Option<RecordRemovalDetail>, RemovalError>> + Send;

    /// Put records of a removal back, every one when `records` is `None`. A
    /// named record the caller may not see (`removals`) is not in the
    /// removal, and the outcome neither names nor counts one.
    fn restore(
        &self,
        scope: &RemovalScope,
        removal_id: Uuid,
        records: Option<&[RemovedRecord]>,
    ) -> impl Future<Output = Result<RestoreOutcome, RemovalError>> + Send;

    /// What deleting `records` would take, when the actor may delete them.
    fn deletion_set(
        &self,
        scope: &RemovalScope,
        records: &[RemovedRecord],
    ) -> impl Future<Output = Result<DeletionSet, RemovalError>> + Send;

    /// Delete the command's records, if they still match its revision, and
    /// keep a copy in the Trash.
    fn delete_records(
        &self,
        scope: &RemovalScope,
        command: &DeletionCommand,
    ) -> impl Future<Output = Result<DeletionCommitted, RemovalError>> + Send;
}

/// Tells a member an admin stopped their mailbox sharing. Best effort: a
/// notice that fails never undoes the stop.
// async_trait: the service holds it as `Arc<dyn RemovalNotices>`.
#[async_trait::async_trait]
pub trait RemovalNotices: Send + Sync {
    /// Tell `member` their mailbox stopped sharing with `team_id`, and what
    /// the removal after it moved to the Trash. `key` makes one notice per
    /// key however often it is sent.
    async fn sharing_stopped(&self, team_id: Uuid, member: &str, key: Uuid, trashed: TrashedCounts);
}

/// The operations inbound adapters call.
pub trait MailboxRemovals: Send + Sync + 'static {
    /// Mailboxes an admin can remove records of.
    fn shared_mailboxes(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<Vec<SharedMailbox>, RemovalError>> + Send;

    /// What a removal would take.
    fn preview(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        link_id: Uuid,
    ) -> impl Future<Output = Result<RemovalPreview, RemovalError>> + Send;

    /// Remove what a previewed mailbox alone added.
    fn remove(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        command: &RemovalCommand,
    ) -> impl Future<Output = Result<RemovalOutcome, RemovalError>> + Send;

    /// The Trash.
    fn removals(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<Vec<RecordRemoval>, RemovalError>> + Send;

    /// One removal in the Trash.
    fn removal(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        removal_id: Uuid,
    ) -> impl Future<Output = Result<RecordRemovalDetail, RemovalError>> + Send;

    /// Restore records from the Trash.
    fn restore(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        removal_id: Uuid,
        records: Option<&[RemovedRecord]>,
    ) -> impl Future<Output = Result<RestoreOutcome, RemovalError>> + Send;

    /// What deleting records would take.
    fn preview_deletion(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        records: &[RemovedRecord],
    ) -> impl Future<Output = Result<DeletionPreview, RemovalError>> + Send;

    /// Delete previewed records into the Trash.
    fn delete(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        command: &DeletionCommand,
    ) -> impl Future<Output = Result<DeletionOutcome, RemovalError>> + Send;
}

/// Removals for a mailbox's owner, and for admins and owners on any mailbox
/// of the team.
pub struct MailboxRemovalService<R> {
    repository: R,
    notices: Option<Arc<dyn RemovalNotices>>,
    record_changes: Option<Arc<dyn RecordChanges>>,
}

impl<R: MailboxRemovalRepository> MailboxRemovalService<R> {
    /// A service that sends no notices.
    pub fn new(repository: R) -> Self {
        Self {
            repository,
            notices: None,
            record_changes: None,
        }
    }

    /// Attach the notices to members whose sharing an admin stops.
    pub fn with_notices(mut self, notices: Arc<dyn RemovalNotices>) -> Self {
        self.notices = Some(notices);
        self
    }

    /// Tell the viewers of deleted records to drop them.
    pub fn with_record_changes(mut self, changes: Arc<dyn RecordChanges>) -> Self {
        self.record_changes = Some(changes);
        self
    }

    async fn scope(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<RemovalScope, RemovalError> {
        // A team-scoped agent acts for no one, so it owns no mailbox and
        // holds no role.
        let actor = access
            .member_user()
            .ok_or(RemovalError::PermissionRequired)?
            .to_owned();
        access.check_access(&self.repository).await?;
        Ok(RemovalScope {
            team_id: access.team_id(),
            actor,
            admin: access.has_admin_role(),
        })
    }

    async fn mailbox(
        &self,
        scope: &RemovalScope,
        link_id: Uuid,
    ) -> Result<SharedMailbox, RemovalError> {
        self.listed_mailbox(scope, link_id)
            .await?
            .ok_or(RemovalError::MailboxUnavailable)
    }

    async fn listed_mailbox(
        &self,
        scope: &RemovalScope,
        link_id: Uuid,
    ) -> Result<Option<SharedMailbox>, RemovalError> {
        let Some(mailbox) = self
            .repository
            .shared_mailbox(scope.team_id, link_id)
            .await?
        else {
            return Ok(None);
        };
        let own = !mailbox.is_shared_inbox && mailbox.user_id.eq_ignore_ascii_case(&scope.actor);
        if scope.admin || own {
            Ok(Some(mailbox))
        } else {
            // A member learns nothing about a teammate's or shared mailbox.
            Err(RemovalError::MailboxUnavailable)
        }
    }
}

fn check_deletion_records(records: &[RemovedRecord]) -> Result<(), RemovalError> {
    if records.is_empty() {
        return Err(RemovalError::Invalid("name at least one record".into()));
    }
    if records.len() > MAX_DELETE_RECORDS {
        return Err(RemovalError::Invalid(format!(
            "delete at most {MAX_DELETE_RECORDS} records at a time"
        )));
    }
    Ok(())
}

/// The answer to a request whose removal already committed.
fn replayed(span: &tracing::Span, committed: RemovalCommitted) -> RemovalOutcome {
    if let Some(removal_id) = committed.removal_id {
        span.record("removal_id", tracing::field::display(removal_id));
    }
    span.record("replayed", true);
    RemovalOutcome {
        removal_id: committed.removal_id,
        companies: committed.companies,
        contacts: committed.contacts,
        purge_after: committed.purge_after,
        stopped_sharing: false,
    }
}

impl<R: MailboxRemovalRepository> MailboxRemovals for MailboxRemovalService<R> {
    #[tracing::instrument(name = "crm.mailbox_removal.mailboxes", skip_all, fields(team_id = %access.team_id(), mailboxes = tracing::field::Empty), err)]
    async fn shared_mailboxes(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<Vec<SharedMailbox>, RemovalError> {
        let scope = self.scope(access).await?;
        if !scope.admin {
            return Err(RemovalError::PermissionRequired);
        }
        let mailboxes = self.repository.shared_mailboxes(scope.team_id).await?;
        tracing::Span::current().record("mailboxes", mailboxes.len());
        Ok(mailboxes)
    }

    #[tracing::instrument(
        name = "crm.mailbox_removal.preview",
        skip_all,
        fields(team_id = %access.team_id(), link_id = %link_id, companies = tracing::field::Empty, contacts = tracing::field::Empty, archived_companies = tracing::field::Empty),
        err
    )]
    async fn preview(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        link_id: Uuid,
    ) -> Result<RemovalPreview, RemovalError> {
        let scope = self.scope(access).await?;
        let mailbox = self.mailbox(&scope, link_id).await?;
        let records = self
            .repository
            .qualify(scope.team_id, link_id, scope.admin)
            .await?;
        let preview = RemovalPreview::new(mailbox, &records);
        let span = tracing::Span::current();
        span.record("companies", preview.companies);
        span.record("contacts", preview.contacts);
        span.record("archived_companies", preview.archived_companies);
        Ok(preview)
    }

    #[tracing::instrument(
        name = "crm.mailbox_removal.remove",
        skip_all,
        fields(
            team_id = %access.team_id(),
            link_id = %command.link_id,
            admin = tracing::field::Empty,
            stopped_sharing = tracing::field::Empty,
            removal_id = tracing::field::Empty,
            companies = tracing::field::Empty,
            contacts = tracing::field::Empty,
            replayed = tracing::field::Empty,
            notified = tracing::field::Empty,
        ),
        err
    )]
    async fn remove(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        command: &RemovalCommand,
    ) -> Result<RemovalOutcome, RemovalError> {
        let scope = self.scope(access).await?;
        let span = tracing::Span::current();
        span.record("admin", scope.admin);
        let Some(mut mailbox) = self.listed_mailbox(&scope, command.link_id).await? else {
            // A removal that took every person the mailbox found leaves it
            // unlisted, so a retry of that removal is answered from its key.
            let committed = self
                .repository
                .replayed_removal(&scope, command)
                .await?
                .ok_or(RemovalError::MailboxUnavailable)?;
            return Ok(replayed(&span, committed));
        };
        let own = !mailbox.is_shared_inbox && mailbox.user_id.eq_ignore_ascii_case(&scope.actor);
        if mailbox.sharing {
            // The mailbox may have shared again since this request's removal
            // committed: its retry gets that removal and stops nothing.
            if let Some(committed) = self.repository.replayed_removal(&scope, command).await? {
                return Ok(replayed(&span, committed));
            }
            if !scope.admin {
                return Err(RemovalError::StillSharing);
            }
        }
        let repository = self.repository.clone();
        // Promoted shared inboxes have no single member owner to notify.
        let notices = self
            .notices
            .clone()
            .filter(|_| !own && !mailbox.is_shared_inbox);
        let command = command.clone();
        // From the stop on, the work runs to its end even when the request is
        // dropped, so an owner whose sharing stopped always hears of it.
        let (stopped_sharing, committed) = tokio::spawn(
            async move {
                let span = tracing::Span::current();
                let mut stop = None;
                if mailbox.sharing {
                    // Its own transaction, so the removal after it never holds
                    // the team's privacy lock around a bulk delete. If the
                    // removal fails, sharing stays stopped and the admin can
                    // try again.
                    stop = repository
                        .stop_sharing(&scope, &mailbox, command.request_key)
                        .await?;
                    mailbox.sharing = false;
                }
                let stopped_sharing = stop.is_some();
                span.record("stopped_sharing", stopped_sharing);
                let committed = repository.remove(&scope, &mailbox, &command).await;
                let Some(notices) = notices else {
                    return Ok((stopped_sharing, committed));
                };
                let trashed = match &committed {
                    Ok(c) if !c.replayed => TrashedCounts {
                        companies: u32::try_from(c.companies.len()).unwrap_or(u32::MAX),
                        contacts: u32::try_from(c.contacts.len()).unwrap_or(u32::MAX),
                    },
                    _ => TrashedCounts::default(),
                };
                let counted = trashed != TrashedCounts::default();
                // After the removal, so the notice says what it moved to the
                // Trash; a failed one still tells the owner sharing stopped.
                // What follows a stop goes under the stop's own entry,
                // whichever removal sends it: the retry after the counts
                // changed tells the owner once, and a removal after a Restore
                // tells them nothing again while the first notice is kept.
                let key = match stop {
                    Some(stop) if counted => Some(stop),
                    Some(_) => Some(command.request_key),
                    None if counted && scope.admin => repository
                        .standing_admin_stop(scope.team_id, &mailbox)
                        .await
                        .unwrap_or_else(|error| {
                            tracing::warn!(error = ?error, "could not tell whether a removal owes its owner a notice");
                            None
                        }),
                    None => None,
                };
                span.record("notified", key.is_some());
                if let Some(key) = key {
                    notices
                        .sharing_stopped(scope.team_id, &mailbox.user_id, key, trashed)
                        .await;
                }
                Ok::<_, RemovalError>((stopped_sharing, committed))
            }
            .instrument(span.clone()),
        )
        .await
        .map_err(|error| {
            RemovalError::Crm(CrmError::StorageLayerError(anyhow::anyhow!(
                "the removal task stopped: {error}"
            )))
        })??;
        let committed = committed?;
        if let Some(removal_id) = committed.removal_id {
            span.record("removal_id", tracing::field::display(removal_id));
        }
        span.record("companies", committed.companies.len());
        span.record("contacts", committed.contacts.len());
        span.record("replayed", committed.replayed);
        Ok(RemovalOutcome {
            removal_id: committed.removal_id,
            companies: committed.companies,
            contacts: committed.contacts,
            purge_after: committed.purge_after,
            stopped_sharing,
        })
    }

    #[tracing::instrument(name = "crm.trash.list", skip_all, fields(team_id = %access.team_id(), removals = tracing::field::Empty), err)]
    async fn removals(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<Vec<RecordRemoval>, RemovalError> {
        let scope = self.scope(access).await?;
        let removals = self.repository.removals(&scope).await?;
        tracing::Span::current().record("removals", removals.len());
        Ok(removals)
    }

    #[tracing::instrument(name = "crm.trash.read", skip_all, fields(team_id = %access.team_id(), removal_id = %removal_id), err)]
    async fn removal(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        removal_id: Uuid,
    ) -> Result<RecordRemovalDetail, RemovalError> {
        let scope = self.scope(access).await?;
        self.repository
            .removal(&scope, removal_id)
            .await?
            .ok_or(RemovalError::RemovalUnavailable)
    }

    #[tracing::instrument(
        name = "crm.trash.restore",
        skip_all,
        fields(
            team_id = %access.team_id(),
            removal_id = %removal_id,
            requested = records.map(<[RemovedRecord]>::len),
            companies = tracing::field::Empty,
            contacts = tracing::field::Empty,
            skipped = tracing::field::Empty,
        ),
        err
    )]
    async fn restore(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        removal_id: Uuid,
        records: Option<&[RemovedRecord]>,
    ) -> Result<RestoreOutcome, RemovalError> {
        if let Some(records) = records {
            if records.is_empty() {
                return Err(RemovalError::Invalid("name at least one record".into()));
            }
            if records.len() > super::MAX_RESTORE_RECORDS {
                return Err(RemovalError::Invalid(format!(
                    "restore at most {} records at a time, or restore all",
                    super::MAX_RESTORE_RECORDS
                )));
            }
        }
        let scope = self.scope(access).await?;
        let outcome = self.repository.restore(&scope, removal_id, records).await?;
        let span = tracing::Span::current();
        span.record("companies", outcome.restored_companies.len());
        span.record("contacts", outcome.restored_contacts.len());
        span.record(
            "skipped",
            u64::from(outcome.skipped_companies) + u64::from(outcome.skipped_contacts),
        );
        Ok(outcome)
    }
    #[tracing::instrument(
        name = "crm.record_deletion.preview",
        skip_all,
        fields(
            team_id = %access.team_id(),
            requested = records.len(),
            companies = tracing::field::Empty,
            contacts = tracing::field::Empty,
            pipelines = tracing::field::Empty,
            discussions = tracing::field::Empty,
        ),
        err
    )]
    async fn preview_deletion(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        records: &[RemovedRecord],
    ) -> Result<DeletionPreview, RemovalError> {
        check_deletion_records(records)?;
        let scope = self.scope(access).await?;
        let set = self.repository.deletion_set(&scope, records).await?;
        let span = tracing::Span::current();
        span.record("companies", set.companies.len());
        span.record("contacts", set.contacts.len());
        span.record("pipelines", set.pipelines);
        span.record("discussions", set.discussions);
        Ok(DeletionPreview::from(&set))
    }

    #[tracing::instrument(
        name = "crm.record_deletion.delete",
        skip_all,
        fields(
            team_id = %access.team_id(),
            requested = command.records.len(),
            block_domains = command.block_domains,
            removal_id = tracing::field::Empty,
            companies = tracing::field::Empty,
            contacts = tracing::field::Empty,
            blocked_domains = tracing::field::Empty,
            replayed = tracing::field::Empty,
        ),
        err
    )]
    async fn delete(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        command: &DeletionCommand,
    ) -> Result<DeletionOutcome, RemovalError> {
        check_deletion_records(&command.records)?;
        let scope = self.scope(access).await?;
        let (companies, contacts) = DeletionCommand::split(&command.records);
        let named: Vec<ChangedRecord> = companies
            .iter()
            .copied()
            .map(ChangedRecord::Company)
            .chain(contacts.iter().copied().map(ChangedRecord::Contact))
            .collect();
        let viewers_before = match &self.record_changes {
            Some(changes) => changes.viewers(&named).await,
            None => Vec::new(),
        };
        let DeletionCommitted {
            outcome,
            detached,
            company_people,
            replayed,
        } = self.repository.delete_records(&scope, command).await?;
        let span = tracing::Span::current();
        span.record("removal_id", tracing::field::display(outcome.removal_id));
        span.record("companies", outcome.companies.len());
        span.record("contacts", outcome.contacts.len());
        span.record("blocked_domains", outcome.blocked_domains.len());
        span.record("replayed", replayed);
        if !replayed && let Some(changes) = &self.record_changes {
            tell_deletion(
                changes.as_ref(),
                &scope.actor,
                (companies, contacts),
                viewers_before,
                company_people,
                detached,
            );
        }
        Ok(outcome)
    }
}

/// Tell the viewers of a committed deletion of the `named` companies and
/// people. Each company goes with its Team people, whose viewers its own
/// stand for, as in a visibility change; the named people and the actor's
/// own go as themselves; and the people it left behind are told they changed.
fn tell_deletion(
    changes: &dyn RecordChanges,
    actor: &str,
    (companies, contacts): (Vec<Uuid>, Vec<Uuid>),
    viewers_before: Vec<RecordViewers>,
    company_people: Vec<DeletedCompanyPeople>,
    detached: Vec<Uuid>,
) {
    let named_people: HashSet<Uuid> = contacts.iter().copied().collect();
    let (company_viewers, mut people_viewers): (Vec<_>, Vec<_>) = viewers_before
        .into_iter()
        .partition(|viewers| matches!(viewers.record, ChangedRecord::Company(_)));
    let mut people: Vec<ChangedRecord> = contacts.into_iter().map(ChangedRecord::Contact).collect();
    for company in companies {
        let viewers = company_viewers
            .iter()
            .find(|viewers| viewers.record == ChangedRecord::Company(company))
            .map(|viewers| viewers.users.clone())
            .unwrap_or_default();
        let deleted = company_people
            .iter()
            .find(|deleted| deleted.company == company);
        let unnamed = |ids: &[Uuid]| -> Vec<Uuid> {
            ids.iter()
                .copied()
                .filter(|person| !named_people.contains(person))
                .collect()
        };
        let team = deleted
            .map(|deleted| unnamed(&deleted.team))
            .unwrap_or_default();
        changes.company_visibility_changed(company, team, viewers);
        let own: Vec<(Uuid, String)> = deleted
            .map(|deleted| unnamed(&deleted.own))
            .unwrap_or_default()
            .into_iter()
            .map(|person| (person, actor.to_owned()))
            .collect();
        people.extend(
            own.iter()
                .map(|(person, _)| ChangedRecord::Contact(*person)),
        );
        people_viewers.extend(seen_by_owners(&own));
    }
    if !people.is_empty() {
        changes.visibility_changed(people, people_viewers);
    }
    changes.records_changed(detached.into_iter().map(ChangedRecord::Contact).collect());
}
