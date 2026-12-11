//! Inbox removal is distinct from leaving a shared inbox. Credentials remain
//! with their consenting principal; a participant's departure cannot silently
//! delete the other participants' mailbox.

use super::telemetry::defer_reason;
use super::*;
use crate::models::UserProvider;
use email_api_client_core::models::RateLimitOrigin;
use email_types::service::pubsub::DeletionReason;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::time::Duration;

mod deleted_user;
mod recovery;
pub use deleted_user::{InboxDeletionQueue, UserInboxDeletionError};
pub use recovery::{
    CLEANUP_ATTEMPT_TIMEOUT, EffectOutcome, RemovalCursor, RemovalRecovery, RemovalSweep,
};
use recovery::{Disposition, STALLED_AFTER, STALLED_LIMIT, attempt_timeout, disposition};

#[derive(Debug, thiserror::Error)]
pub enum InboxLifecycleError {
    #[error("inbox not found")]
    NotFound,
    #[error("not authorized for this inbox")]
    Forbidden,
    #[error("inbox is disconnecting; wait for removal to finish")]
    Disconnecting,
    #[error("inbox changed; retry the operation")]
    Changed,
    #[error("inbox lifecycle is temporarily unavailable")]
    Unavailable,
    /// Another transaction held the inbox's rows past the lock timeout; the
    /// same request succeeds once it finishes.
    #[error("inbox is busy; retry the operation")]
    Contended,
}
#[derive(Clone)]
pub struct InboxActor {
    pub macro_id: MacroUserIdStr<'static>,
    pub credential_owner: String,
}

/// The relationship that matched a deleted credential owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DeletedUserBindingKind {
    Custodian,
    Owner,
}

#[derive(Clone)]
pub struct DeletedUserBinding {
    pub actor: InboxActor,
    pub link_id: Uuid,
    pub kind: DeletedUserBindingKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailboxCustodian {
    pub actor_id: String,
    pub credential_owner: String,
    pub grant_id: Uuid,
    pub grant_generation: i64,
    pub scopes: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxLifecycleSnapshot {
    pub link_id: Uuid,
    pub owner: String,
    pub provider: UserProvider,
    pub promoted: bool,
    pub delegates: Vec<String>,
    pub sync_generation: i64,
    pub grant_id: Option<Uuid>,
    pub grant_generation: i64,
    pub credential_owner: String,
    pub disconnecting: bool,
    pub custodians: Vec<MailboxCustodian>,
}
impl InboxLifecycleSnapshot {
    fn accessible(&self, actor: &str) -> bool {
        self.owner == actor || self.delegates.iter().any(|delegate| delegate == actor)
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InboxRemoval {
    Disconnect,
    Detach {
        replace_custodian: bool,
        replacement: Option<MailboxCustodian>,
    },
}
#[derive(Debug, Clone)]
pub struct InboxResync {
    pub run_id: Uuid,
    pub already_in_progress: bool,
    /// Latest future provider deadline for this binding's Inbox or catalog.
    pub provider_retry_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InboxLifecycleEffect {
    GmailHistory {
        work: super::gmail_history::HistoryWork,
    },
    GmailHistoryBatch {
        work: Vec<super::gmail_history::HistoryWork>,
    },
    /// Remove only subscriptions reserved for this binding. Missing/revoked
    /// credentials are terminal cleanup outcomes; transient failures retry.
    CleanupMicrosoftWatches {
        grant_generation: i64,
        sync_generation: i64,
        attempt_ids: Vec<Uuid>,
        provider_ids: Vec<String>,
    },
    RevokeMicrosoftGrant {
        grant_id: Uuid,
        generation: i64,
        owner: String,
    },
    /// Close sockets and erase encrypted IMAP credentials before local purge.
    DisconnectImap {
        sync_generation: i64,
        grant_generation: i64,
    },
    DeleteMailbox {
        reason: DeletionReason,
    },
    GmailBackfill {
        job_id: Uuid,
    },
    AccessRemoved {
        viewer: String,
    },
}
impl InboxLifecycleEffect {
    /// The effect's `kind`, as its outbox payload stores it.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::GmailHistory { .. } => "gmail_history",
            Self::GmailHistoryBatch { .. } => "gmail_history_batch",
            Self::CleanupMicrosoftWatches { .. } => "cleanup_microsoft_watches",
            Self::RevokeMicrosoftGrant { .. } => "revoke_microsoft_grant",
            Self::DisconnectImap { .. } => "disconnect_imap",
            Self::DeleteMailbox { .. } => "delete_mailbox",
            Self::GmailBackfill { .. } => "gmail_backfill",
            Self::AccessRemoved { .. } => "access_removed",
        }
    }
}
pub struct InboxLifecycleLease {
    pub id: Uuid,
    pub lease_id: Uuid,
    pub link_id: Uuid,
    pub effect: InboxLifecycleEffect,
    /// Claims of this effect so far, this one included.
    pub attempts: i32,
    /// How long ago the effect was queued.
    pub queued_for: Duration,
}

pub trait InboxLifecycleRepository: Send + Sync + 'static {
    fn snapshot(
        &self,
        link: Uuid,
    ) -> impl Future<Output = Result<InboxLifecycleSnapshot, InboxLifecycleError>> + Send;
    /// Compare the complete snapshot under a mailbox lock, detach the caller,
    /// fence obsolete work, and commit downstream work in the same transaction.
    fn remove(
        &self,
        actor: &InboxActor,
        expected: &InboxLifecycleSnapshot,
        decision: &InboxRemoval,
        reason: DeletionReason,
    ) -> impl Future<Output = Result<(), InboxLifecycleError>> + Send;
    fn resync(
        &self,
        actor: &InboxActor,
        expected: &InboxLifecycleSnapshot,
    ) -> impl Future<Output = Result<InboxResync, InboxLifecycleError>> + Send;
    /// Includes consenting participants whose delegation edge was removed by
    /// account deletion. This input comes only from the internal deletion queue.
    /// Returns relationship facts; the service decides their processing order.
    /// An owner binding is returned only for an inbox of the deleted user's own
    /// account: holding the credentials another account's inbox syncs with is a
    /// custodian binding, so deleting that user cannot disconnect the inbox.
    fn bindings_for_deleted_user(
        &self,
        owner: &str,
    ) -> impl Future<Output = Result<Vec<DeletedUserBinding>, InboxLifecycleError>> + Send;
    fn ready_for_delete(
        &self,
        link: Uuid,
    ) -> impl Future<Output = Result<bool, InboxLifecycleError>> + Send;
    fn claim_effect(
        &self,
        lease: Uuid,
    ) -> impl Future<Output = Result<Option<InboxLifecycleLease>, MailboxError>> + Send;
    fn finish_effect(
        &self,
        lease: &InboxLifecycleLease,
        outcome: EffectOutcome,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
    /// Queues the delete again for inboxes whose removal started over
    /// `stalled_for` ago and has no removal work queued, at most `limit` of
    /// them, and returns their ids. One sweep runs at a time; another returns
    /// none.
    fn resume_stalled_removals(
        &self,
        stalled_for: Duration,
        limit: u32,
        after: Option<RemovalCursor>,
    ) -> impl Future<Output = Result<RemovalSweep, MailboxError>> + Send;
}
pub trait InboxLifecycleEffects: Send + Sync + 'static {
    fn apply(
        &self,
        link: Uuid,
        effect: &InboxLifecycleEffect,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
}
pub struct InboxLifecycleService<R, E> {
    repo: R,
    effects: E,
    recovery: RemovalRecovery,
}
impl<R, E> InboxLifecycleService<R, E> {
    pub fn new(repo: R, effects: E) -> Self {
        Self {
            repo,
            effects,
            recovery: RemovalRecovery::default(),
        }
    }

    /// Follows `recovery` for giving up on subscription cleanups and resending
    /// lost deletes; without it both stay off.
    pub fn with_removal_recovery(mut self, recovery: RemovalRecovery) -> Self {
        self.recovery = recovery;
        self
    }
}
impl<R: InboxLifecycleRepository, E: InboxLifecycleEffects> InboxLifecycleService<R, E> {
    pub async fn remove(&self, actor: &InboxActor, link: Uuid) -> Result<(), InboxLifecycleError> {
        let snapshot = self.repo.snapshot(link).await?;
        if !snapshot.accessible(actor.macro_id.as_ref()) {
            return Err(InboxLifecycleError::Forbidden);
        }
        let decision = removal(&snapshot, actor);
        self.repo
            .remove(
                actor,
                &snapshot,
                &decision,
                DeletionReason::ManuallyDisabled,
            )
            .await
    }
    #[tracing::instrument(skip_all, name = "email.inbox.resync", fields(
        mailbox.link_id = %link,
        sync.provider_retry_at = tracing::field::Empty,
    ))]
    pub async fn resync(
        &self,
        actor: &InboxActor,
        link: Uuid,
    ) -> Result<InboxResync, InboxLifecycleError> {
        let snapshot = self.repo.snapshot(link).await?;
        if !snapshot.accessible(actor.macro_id.as_ref()) {
            return Err(InboxLifecycleError::Forbidden);
        }
        if snapshot.disconnecting {
            return Err(InboxLifecycleError::Disconnecting);
        }
        let result = self.repo.resync(actor, &snapshot).await?;
        if let Some(until) = result.provider_retry_at {
            tracing::Span::current().record("sync.provider_retry_at", until.timestamp_millis());
        }
        Ok(result)
    }
    pub async fn deleted_user(&self, owner: &str) -> Result<(), InboxLifecycleError> {
        let mut bindings = self.repo.bindings_for_deleted_user(owner).await?;

        // Detach custody before an owner disconnect makes subsequent removals
        // no-ops. Repository row order must not decide which cleanup runs.
        bindings.sort_unstable_by(|left, right| {
            (left.link_id, left.kind, left.actor.macro_id.as_ref()).cmp(&(
                right.link_id,
                right.kind,
                right.actor.macro_id.as_ref(),
            ))
        });

        // A self-custodian matches both roles, but still has only one removal.
        let mut seen_bindings = HashSet::new();
        bindings.retain(|binding| {
            seen_bindings.insert((binding.link_id, binding.actor.macro_id.clone()))
        });

        for DeletedUserBinding {
            actor,
            link_id: link,
            ..
        } in bindings
        {
            let snapshot = match self.repo.snapshot(link).await {
                Ok(snapshot) => snapshot,
                Err(InboxLifecycleError::NotFound) => continue,
                Err(error) => return Err(error),
            };
            let decision = removal(&snapshot, &actor);
            self.repo
                .remove(&actor, &snapshot, &decision, DeletionReason::UserDeleted)
                .await?;
        }
        Ok(())
    }
    /// Internal deletion queue entrypoint. The first delivery freezes the link
    /// and records cleanup durably; a later delivery performs physical teardown.
    pub async fn prepare_delete(
        &self,
        link: Uuid,
        reason: DeletionReason,
    ) -> Result<bool, InboxLifecycleError> {
        let snapshot = self.repo.snapshot(link).await?;
        if snapshot.disconnecting {
            return self.repo.ready_for_delete(link).await;
        }
        let actor = InboxActor {
            macro_id: MacroUserIdStr::try_from(snapshot.owner.clone())
                .map_err(|_| InboxLifecycleError::Unavailable)?,
            credential_owner: snapshot.credential_owner.clone(),
        };
        self.repo
            .remove(&actor, &snapshot, &InboxRemoval::Disconnect, reason)
            .await?;
        Ok(false)
    }
    /// Runs one due effect, logging its own failures with the link and the
    /// effect's kind. Returns whether there was one.
    pub async fn publish_once(&self) -> Result<bool, MailboxError> {
        let lease = match self.repo.claim_effect(macro_uuid::generate_uuid_v7()).await {
            Ok(Some(lease)) => lease,
            Ok(None) => return Ok(false),
            Err(error) => {
                tracing::warn!(%error, "failed to claim an inbox lifecycle effect");
                return Err(error);
            }
        };
        let span = tracing::info_span!(
            "email.lifecycle.effect",
            link_id = %lease.link_id,
            kind = lease.effect.kind(),
            attempt = lease.attempts,
            queued_for_secs = i64::try_from(lease.queued_for.as_secs()).unwrap_or(i64::MAX),
            outcome = tracing::field::Empty,
        );
        self.run(lease).instrument(span).await
    }

    async fn run(&self, lease: InboxLifecycleLease) -> Result<bool, MailboxError> {
        let result = self.apply_effect(&lease).await;
        // Re-read the switch before settling so turning recovery off mid-attempt
        // immediately prevents destructive `LeftToExpire` settlement.
        let disposition = disposition(self.recovery.enabled(), &lease, result.is_ok());
        if let Err(error) = self.repo.finish_effect(&lease, disposition.outcome()).await {
            tracing::Span::current().record("outcome", "settlement_failed");
            tracing::warn!(link_id = %lease.link_id, kind = lease.effect.kind(), %error, effect_error = %result.as_ref().err().map(ToString::to_string).unwrap_or_default(), "failed to settle an inbox lifecycle effect");
            return Err(error);
        }
        tracing::Span::current().record("outcome", disposition.name());
        if let Err(error) = &result {
            log_failure(&lease, disposition, error);
        }
        match (result, disposition) {
            (Err(error), Disposition::Retry) => Err(error),
            _ => Ok(true),
        }
    }

    async fn apply_effect(&self, lease: &InboxLifecycleLease) -> Result<(), MailboxError> {
        let apply = self.effects.apply(lease.link_id, &lease.effect);
        match attempt_timeout(self.recovery.enabled(), &lease.effect) {
            Some(limit) => tokio::time::timeout(limit, apply)
                .await
                .unwrap_or_else(|_| {
                    Err(MailboxError::Provider(EmailApiError::Transient {
                        message: "Microsoft subscription cleanup timed out".into(),
                    }))
                }),
            None => apply.await,
        }
    }

    /// Queues the delete again for inboxes whose removal stalled with nothing
    /// left to finish it, such as a delete message that was dead-lettered
    /// before recovery kept its row. Off, it does nothing.
    pub async fn resume_stalled_removals(
        &self,
        after: Option<RemovalCursor>,
    ) -> Result<RemovalSweep, MailboxError> {
        if !self.recovery.enabled() {
            return Ok(RemovalSweep {
                next: after,
                ..RemovalSweep::default()
            });
        }
        let span = tracing::info_span!(
            "email.lifecycle.resume_stalled_removals",
            resumed = tracing::field::Empty,
        );
        async {
            let sweep = self
                .repo
                .resume_stalled_removals(STALLED_AFTER, STALLED_LIMIT, after)
                .await
                .inspect_err(
                    |error| tracing::warn!(%error, "failed to resume stalled inbox removals"),
                )?;
            tracing::Span::current().record(
                "resumed",
                i64::try_from(sweep.resumed.len()).unwrap_or(i64::MAX),
            );
            for link_id in &sweep.resumed {
                tracing::warn!(%link_id, "resuming a stalled inbox removal");
            }
            Ok(sweep)
        }
        .instrument(span)
        .await
    }
}

/// Routine deferrals (a stale lease, the shared request gate) log at debug, as
/// the sync worker's units do; anything else warns with the link and kind.
fn log_failure(lease: &InboxLifecycleLease, disposition: Disposition, error: &MailboxError) {
    let (link_id, kind, attempt) = (lease.link_id, lease.effect.kind(), lease.attempts);
    let defer_reason = defer_reason(error);
    if disposition == Disposition::LeftToExpire {
        tracing::warn!(
            %link_id,
            kind,
            attempt,
            queued_for_secs = i64::try_from(lease.queued_for.as_secs()).unwrap_or(i64::MAX),
            defer_reason,
            %error,
            "gave up removing the inbox's Microsoft subscriptions; they expire on their own"
        );
        return;
    }
    match error {
        MailboxError::Stale
        | MailboxError::Provider(EmailApiError::RateLimited {
            origin: RateLimitOrigin::Gate(_),
            ..
        }) => {
            tracing::debug!(%link_id, kind, attempt, defer_reason, %error, "inbox lifecycle effect deferred");
        }
        _ => {
            tracing::warn!(%link_id, kind, attempt, defer_reason, %error, "inbox lifecycle effect failed");
        }
    }
}

/// Whether removing an inbox disconnects it for everyone and deletes its data,
/// rather than only taking the remover's access away: its owner removes it, or
/// the last person a promoted shared inbox is still shared with leaves it.
pub(crate) fn removal_disconnects(owner: bool, promoted: bool, others_keep_access: bool) -> bool {
    owner || (promoted && !others_keep_access)
}

fn removal(snapshot: &InboxLifecycleSnapshot, actor: &InboxActor) -> InboxRemoval {
    if removal_disconnects(
        snapshot.owner == actor.macro_id.as_ref(),
        snapshot.promoted,
        snapshot
            .delegates
            .iter()
            .any(|delegate| delegate != actor.macro_id.as_ref()),
    ) {
        return InboxRemoval::Disconnect;
    }
    let replace_custodian = snapshot.provider == UserProvider::Outlook
        && snapshot.credential_owner == actor.credential_owner;
    let replacement = replace_custodian
        .then(|| {
            snapshot
                .custodians
                .iter()
                .find(|candidate| {
                    candidate.actor_id != actor.macro_id.as_ref()
                        && snapshot.accessible(&candidate.actor_id)
                })
                .cloned()
        })
        .flatten();
    InboxRemoval::Detach {
        replace_custodian,
        replacement,
    }
}

#[cfg(test)]
mod test;
