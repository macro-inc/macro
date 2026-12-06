//! Durable desired-state commands. Unknown writes are read back before retrying.

use super::{MailboxError, MailboxGateway, MailboxKey, SyncClaim};
use crate::domain::models::mailbox_action::{MailboxAction, PendingMailboxState};
use email_api_client::domain::models::{
    EmailApiError, FolderRole, MailFolder, MailboxOrganization, MessageAction, ProviderId,
};
use std::future::Future;
use uuid::Uuid;

pub struct CommandLease {
    pub id: Uuid,
    pub lease_id: Uuid,
    pub mailbox: MailboxKey,
    pub action: MailboxAction,
    pub attempts: i32,
}

pub struct CommandTarget {
    pub message_id: Uuid,
    pub provider_id: Option<ProviderId>,
    pub pending: PendingMailboxState,
    /// Draft creation or content synchronization must settle before organization.
    pub awaiting_draft: bool,
    /// A discarded or transferred source must never be resurrected by an old command.
    pub retired: bool,
}

pub struct CommandContext {
    pub authorized: bool,
    pub target: Option<CommandTarget>,
    pub folders: Vec<MailFolder>,
    pub has_errors: bool,
}

#[derive(Clone, Copy)]
pub enum CommandCompletion {
    Succeeded,
    Failed,
    Cancelled,
}

pub trait MailboxCommandRepository: Send + Sync + 'static {
    fn claim_command(
        &self,
        lease_id: Uuid,
    ) -> impl Future<Output = Result<SyncClaim<CommandLease>, MailboxError>> + Send;
    fn renew_command(
        &self,
        lease: &CommandLease,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
    fn command_context(
        &self,
        lease: &CommandLease,
    ) -> impl Future<Output = Result<CommandContext, MailboxError>> + Send;
    fn defer_for_draft(
        &self,
        lease: &CommandLease,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
    /// Advance only a draft baseline matching the exact version our PATCH changed.
    fn record_write_version(
        &self,
        lease: &CommandLease,
        target: &CommandTarget,
        previous: &str,
        current: &str,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
    fn confirm_target(
        &self,
        lease: &CommandLease,
        target: &CommandTarget,
        snapshot: Option<&MailboxOrganization>,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
    fn fail_target(
        &self,
        lease: &CommandLease,
        target: &CommandTarget,
        conflict: bool,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
    fn release_command(
        &self,
        lease: &CommandLease,
        seconds: u32,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
    fn finish_command(
        &self,
        lease: &CommandLease,
        completion: CommandCompletion,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
}

pub trait MailboxCommandGateway: MailboxGateway {
    fn organization(
        &self,
        mailbox: MailboxKey,
        message: &ProviderId,
        folders: &[MailFolder],
    ) -> impl Future<Output = Result<Option<MailboxOrganization>, EmailApiError>> + Send;

    /// Fresh provider facts used once per target before a conditional command write.
    fn live_organization(
        &self,
        mailbox: MailboxKey,
        message: &ProviderId,
        folders: &[MailFolder],
    ) -> impl Future<Output = Result<Option<MailboxOrganization>, EmailApiError>> + Send {
        self.organization(mailbox, message, folders)
    }

    fn apply(
        &self,
        mailbox: MailboxKey,
        message: &ProviderId,
        action: &MessageAction,
        expected_version: Option<&str>,
    ) -> impl Future<
        Output = Result<email_api_client::domain::models::MessageWriteReceipt, EmailApiError>,
    > + Send;
}

pub struct MailboxCommandService<R, G> {
    repo: R,
    provider: G,
}
impl<R, G> MailboxCommandService<R, G> {
    pub fn new(repo: R, provider: G) -> Self {
        Self { repo, provider }
    }
}
impl<R: MailboxCommandRepository, G: MailboxCommandGateway> MailboxCommandService<R, G> {
    pub async fn execute_once(&self) -> Result<bool, MailboxError> {
        let lease = match self
            .repo
            .claim_command(macro_uuid::generate_uuid_v7())
            .await
            .map_err(|error| super::telemetry::claim_failed("commands", error))?
        {
            SyncClaim::Acquired(lease) => lease,
            SyncClaim::Progress => return Ok(true),
            SyncClaim::Idle => return Ok(false),
        };
        let link_id = lease.mailbox.link_id;
        async {
            let result =
                super::maintain_lease(self.execute(&lease), || self.repo.renew_command(&lease))
                    .await;
            if let Err(error) = &result {
                self.repo
                    .release_command(
                        &lease,
                        match error {
                            MailboxError::Provider(e) => super::retry::retry_seconds(e),
                            _ => 30,
                        },
                    )
                    .await?;
            }
            result.map(|()| true)
        }
        .await
        .inspect_err(|error| super::telemetry::log_unit_error(link_id, error))
    }

    async fn execute(&self, lease: &CommandLease) -> Result<(), MailboxError> {
        let context = self.repo.command_context(lease).await?;
        if !context.authorized {
            return self
                .repo
                .finish_command(lease, CommandCompletion::Cancelled)
                .await;
        }
        let Some(target) = context.target else {
            return self
                .repo
                .finish_command(
                    lease,
                    if context.has_errors {
                        CommandCompletion::Failed
                    } else {
                        CommandCompletion::Succeeded
                    },
                )
                .await;
        };
        if target.retired {
            self.repo.fail_target(lease, &target, false).await?;
            return self.repo.release_command(lease, 0).await;
        }
        if target.awaiting_draft {
            return self.repo.defer_for_draft(lease).await;
        }
        let result = self
            .reconcile_target(lease, &target, &context.folders)
            .await;
        match result {
            Ok(()) => self.repo.release_command(lease, 0).await,
            Err(MailboxError::Provider(EmailApiError::Conflict)) if lease.attempts < 8 => {
                self.repo.release_command(lease, 2).await
            }
            Err(MailboxError::Provider(EmailApiError::NotFound)) if lease.attempts < 3 => {
                self.repo.release_command(lease, 5).await
            }
            Err(MailboxError::Provider(EmailApiError::Conflict | EmailApiError::NotFound)) => {
                self.repo.fail_target(lease, &target, true).await?;
                self.repo.release_command(lease, 0).await
            }
            Err(MailboxError::Provider(
                EmailApiError::Permanent { .. } | EmailApiError::Forbidden,
            )) => {
                self.repo.fail_target(lease, &target, false).await?;
                self.repo.release_command(lease, 0).await
            }
            other => other,
        }
    }

    async fn reconcile_target(
        &self,
        lease: &CommandLease,
        target: &CommandTarget,
        folders: &[MailFolder],
    ) -> Result<(), MailboxError> {
        let Some(id) = &target.provider_id else {
            // Macro-only drafts have no provider side effect to acknowledge.
            return self.repo.confirm_target(lease, target, None).await;
        };
        let snapshot = self
            .provider
            .live_organization(lease.mailbox, id, folders)
            .await?
            .ok_or(EmailApiError::NotFound)?;
        if let Some(action) = provider_action(&lease.action, &snapshot, folders)? {
            // No optimistic acknowledgement. After a successful write this
            // attempt reads current state back; after an interrupted one the
            // next attempt reads it before doing anything.
            let receipt = self
                .provider
                .apply(lease.mailbox, id, &action, snapshot.version.as_deref())
                .await?;
            if &receipt.id != id {
                // Public-cloud immutable IDs must survive supported folder moves.
                // Keep the pending intent visible instead of rebinding by guesswork.
                return Err(EmailApiError::Conflict.into());
            }
            if let (Some(previous), Some(current)) =
                (snapshot.version.as_deref(), receipt.version.as_deref())
            {
                // The next attempt finds the write applied and only confirms
                // it, so a draft baseline left at `previous` would read as
                // another client's edit.
                super::record_after_provider("commands", || {
                    self.repo
                        .record_write_version(lease, target, previous, current)
                })
                .await?;
            }
            // Read back while this attempt still knows its write landed. The
            // owner can change the message again before the next attempt, as
            // when they take a flag off in Outlook right after Macro set it;
            // that attempt would take their change for a write that never
            // landed and write over it. A read past the version written over
            // holds the write and anything newer, so it confirms; one still
            // at that version, or without versions, leaves it to the next
            // attempt.
            let current = self
                .provider
                .live_organization(lease.mailbox, id, folders)
                .await?
                .ok_or(EmailApiError::NotFound)?;
            if current.version.is_none() || current.version == snapshot.version {
                return Ok(());
            }
            return self
                .repo
                .confirm_target(lease, target, Some(&current))
                .await;
        }
        self.repo
            .confirm_target(lease, target, Some(&snapshot))
            .await
    }
}

fn provider_action(
    action: &MailboxAction,
    current: &MailboxOrganization,
    folders: &[MailFolder],
) -> Result<Option<MessageAction>, EmailApiError> {
    let destination = match action {
        MailboxAction::Read(value) => {
            return Ok((current.state.is_read != *value).then_some(MessageAction::SetRead(*value)));
        }
        MailboxAction::Flagged(value) => {
            return Ok(
                (current.state.is_flagged != *value).then_some(MessageAction::SetFlagged(*value))
            );
        }
        MailboxAction::Category { name, present } => {
            let contains = current.tags.contains(name);
            if contains == *present {
                return Ok(None);
            }
            let mut tags = current.tags.clone();
            if *present {
                tags.push(name.clone());
            } else {
                tags.retain(|tag| tag != name);
            }
            return Ok(Some(MessageAction::SetTags(tags)));
        }
        MailboxAction::Archived(true) if current.state.in_inbox => FolderRole::Archive,
        // Restoring a conversation never moves its drafts out of Drafts: the
        // move changes the draft's version under a pending send.
        MailboxAction::Archived(false) if !current.state.in_inbox && !current.state.is_draft => {
            FolderRole::Inbox
        }
        MailboxAction::Trashed(true) if !current.state.in_trash => FolderRole::Trash,
        MailboxAction::Trashed(false) if current.state.in_trash => {
            if current.state.is_draft {
                FolderRole::Drafts
            } else {
                FolderRole::Inbox
            }
        }
        MailboxAction::Junk(true) if !current.state.in_junk => FolderRole::Junk,
        MailboxAction::Junk(false) if current.state.in_junk => {
            if current.state.is_draft {
                FolderRole::Drafts
            } else {
                FolderRole::Inbox
            }
        }
        _ => return Ok(None),
    };
    if destination == FolderRole::Archive && !folders.iter().any(|f| f.role == FolderRole::Archive)
    {
        return Ok(Some(MessageAction::Archive));
    }
    let folder = folders
        .iter()
        .find(|f| f.role == destination)
        .ok_or(EmailApiError::Conflict)?;
    Ok(Some(MessageAction::MoveToFolder(folder.id.clone())))
}

#[cfg(test)]
mod test;
