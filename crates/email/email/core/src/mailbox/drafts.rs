//! Draft synchronization and delivery share one fenced, durable state machine.
//! Local editing, provider acceptance and confirmed sending are distinct states.

pub mod content;
pub mod models;
pub mod ports;

#[cfg(test)]
mod test;

use super::MailboxError;
use super::SyncClaim;
use chrono::{Duration, Utc};
use email_api_client_core::models::*;
use models::*;
use ports::*;
use sha2::{Digest, Sha256};
use tracing::Instrument;

const UNCERTAIN_WAIT: Duration = Duration::minutes(10);
const UPLOAD_RANGE_BYTES: usize = 10 * 320 * 1024;
/// How many upload sessions one file may abandon before a refused range stops
/// the draft.
const UPLOAD_RESTARTS: u8 = 3;
const SMALL_ATTACHMENT_BYTES: u64 = 3_000_000;
/// How often one run writes a draft whose version moves between its read and
/// its write before the change counts as a conflict.
const UPDATE_ATTEMPTS: u32 = 3;

#[derive(strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
enum DraftRetryKind {
    LocalContention,
    ProviderThrottle,
    Provider,
    Persistence,
}

pub struct MailboxDraftService<R, G, M> {
    repo: R,
    provider: G,
    materializer: M,
    claim_mode: DraftClaimMode,
}

impl<R, G, M> MailboxDraftService<R, G, M> {
    pub fn with_writes_enabled(mut self, enabled: bool) -> Self {
        self.claim_mode = if enabled {
            DraftClaimMode::All
        } else {
            DraftClaimMode::Reconciliation
        };
        self
    }
    pub fn new(repo: R, provider: G, materializer: M) -> Self {
        Self {
            repo,
            provider,
            materializer,
            claim_mode: DraftClaimMode::All,
        }
    }
}

impl<R: DraftRepository, G: DraftGateway, M: DraftMaterializer> MailboxDraftService<R, G, M> {
    pub async fn execute_once(&self) -> Result<bool, MailboxError> {
        let lease = match self
            .repo
            .claim_draft(macro_uuid::generate_uuid_v7(), self.claim_mode)
            .await
            .map_err(|error| super::telemetry::claim_failed("drafts", error))?
        {
            SyncClaim::Acquired(lease) => lease,
            SyncClaim::Progress => return Ok(true),
            SyncClaim::Idle => return Ok(false),
        };
        let link_id = lease.mailbox.link_id;
        let span = super::telemetry::draft_span(&lease);
        if let Some(due) = lease.input.send_time {
            span.record(
                "draft.send_due_lag_ms",
                (Utc::now() - due).num_milliseconds().max(0),
            );
        }
        async {
            let result =
                super::maintain_lease(self.execute(&lease), || self.repo.renew_draft(&lease)).await;
            let Err(error) = result else {
                return Ok(true);
            };
            if let Some(failure) = failure(&error) {
                self.fail(&lease, failure, Some(&error)).await?;
                return Ok(true);
            }
            if !matches!(error, MailboxError::Stale) {
                let (seconds, kind) = match &error {
                    MailboxError::Provider(EmailApiError::RateLimited {
                        origin: RateLimitOrigin::Local,
                        ..
                    }) => {
                        tracing::Span::current().record(
                            "draft.local_contention_retries",
                            lease
                                .checkpoint
                                .as_ref()
                                .map_or(0, |checkpoint| checkpoint.local_contention_retries)
                                .saturating_add(1) as u64,
                        );
                        // Account contention is not provider pacing. In
                        // particular, the first failure retries promptly.
                        // Persistent contention backs off across claims,
                        // capped at the provider floor, until progress.
                        (
                            5u32.saturating_mul(
                                1u32 << lease.checkpoint.as_ref().map_or(0, |checkpoint| {
                                    checkpoint.local_contention_retries.min(4)
                                }),
                            )
                            .min(60),
                            DraftRetryKind::LocalContention,
                        )
                    }
                    MailboxError::Provider(error @ EmailApiError::RateLimited { .. }) => (
                        super::retry::retry_seconds(error),
                        DraftRetryKind::ProviderThrottle,
                    ),
                    MailboxError::Provider(error) => {
                        (super::retry::retry_seconds(error), DraftRetryKind::Provider)
                    }
                    _ => (30, DraftRetryKind::Persistence),
                };
                let span = tracing::Span::current();
                span.record("retry.seconds", seconds);
                span.record("error.kind", kind.as_ref());
                self.repo.release_draft(&lease, seconds).await?;
            }
            Err(error)
        }
        .instrument(span.clone())
        .await
        .inspect(|_| super::telemetry::record_done(&span, "done"))
        .inspect_err(|error| {
            super::telemetry::record_draft_deferred(&span, error);
            span.in_scope(|| super::telemetry::log_unit_error(link_id, error));
        })
    }

    /// Records why the draft stopped, and logs it with the send attempts that
    /// wait on it.
    async fn fail(
        &self,
        lease: &DraftLease,
        failure: DraftFailure,
        error: Option<&MailboxError>,
    ) -> Result<(), MailboxError> {
        let attempts = self.repo.fail_draft(lease, failure).await?;
        super::telemetry::draft_failed(lease, failure, error, &attempts);
        Ok(())
    }

    async fn execute(&self, lease: &DraftLease) -> Result<(), MailboxError> {
        let actor = lease
            .checkpoint
            .as_ref()
            .map_or(lease.actor_id.as_str(), |c| c.actor_id.as_str());
        let checking_outcome = lease.checkpoint.as_ref().is_some_and(|c| {
            matches!(
                c.stage,
                DraftStage::Creating | DraftStage::Submitting | DraftStage::Confirming
            )
        });
        let actor = if lease.delete_requested || checking_outcome {
            lease.actor_id.as_str()
        } else {
            actor
        };
        if !self.repo.draft_authorized(lease, actor).await? {
            let submitted = lease.checkpoint.as_ref().is_some_and(|checkpoint| {
                checkpoint.submission_started
                    && matches!(
                        checkpoint.stage,
                        DraftStage::Submitting | DraftStage::Confirming
                    )
            });
            let failure = if submitted {
                DraftFailure::SendUnknown
            } else {
                DraftFailure::Denied
            };
            return self.fail(lease, failure, None).await;
        }
        let mut checkpoint = match &lease.checkpoint {
            Some(checkpoint) => checkpoint.clone(),
            None => DraftCheckpoint {
                revision: lease.revision,
                actor_id: lease.actor_id.clone(),
                prepared: self.materializer.prepare_draft(lease).await?,
                stage: DraftStage::Inspect,
                stage_started_at: Utc::now(),
                submission_started: false,
                local_contention_retries: 0,
                send_rejection_reason: None,
                send_refusal: None,
                draft: None,
                completed_files: 0,
                completed_removals: 0,
                transfer: None,
            },
        };
        let local_contention_retries = checkpoint.local_contention_retries;
        checkpoint.local_contention_retries = 0;
        let result = async {
            match checkpoint.stage {
                DraftStage::Inspect => self.inspect(lease, &mut checkpoint).await?,
                DraftStage::Creating => self.recover_creation(lease, &mut checkpoint).await?,
                DraftStage::Updating => self.update(lease, &mut checkpoint).await?,
                DraftStage::Attachments => self.attach(lease, &mut checkpoint).await?,
                DraftStage::Ready => return self.ready(lease, &mut checkpoint).await,
                DraftStage::Deleting => return self.delete(lease, &mut checkpoint).await,
                // An interrupted submission may never have reached the
                // provider. Where submission is idempotent, replay it; the
                // provider returns any outcome it already committed.
                DraftStage::Submitting if self.provider.submission_replayable() => {
                    if checkpoint.send_rejection_reason.is_some() {
                        return self.fail(lease, DraftFailure::SendRejected, None).await;
                    }
                    return self.submit(lease, &mut checkpoint, true).await;
                }
                DraftStage::Submitting | DraftStage::Confirming => {
                    return self.confirm(lease, &mut checkpoint).await;
                }
            }
            self.checkpoint_after_provider(lease, &checkpoint).await?;
            self.repo.release_draft(lease, 2).await
        }
        .await;
        if matches!(
            result,
            Err(MailboxError::Provider(EmailApiError::RateLimited {
                origin: RateLimitOrigin::Local,
                ..
            }))
        ) {
            checkpoint.local_contention_retries = local_contention_retries.saturating_add(1);
            self.checkpoint_after_provider(lease, &checkpoint).await?;
        }
        result
    }

    /// Records the checkpoint that follows a provider call. The provider has
    /// already acted, and a checkpoint left behind is misread on the next run:
    /// a write as another client's edit (a draft conflict), a rejection as an
    /// outcome still unknown. A lock timeout only means the mailbox was busy,
    /// so the checkpoint tries again a few times, each in a fresh transaction.
    async fn checkpoint_after_provider(
        &self,
        lease: &DraftLease,
        checkpoint: &DraftCheckpoint,
    ) -> Result<(), MailboxError> {
        super::record_after_provider("drafts", || self.repo.checkpoint_draft(lease, checkpoint))
            .await
    }

    async fn inspect(
        &self,
        lease: &DraftLease,
        checkpoint: &mut DraftCheckpoint,
    ) -> Result<(), MailboxError> {
        let found = if let Some(id) = &lease.provider_id {
            match self.provider.get_draft(lease.mailbox, id).await? {
                Some(draft) => Some(draft),
                None if lease.delete_requested => None,
                None => return Err(EmailApiError::Conflict.into()),
            }
        } else {
            one_draft(
                self.provider
                    .find_drafts(lease.mailbox, lease.message_id)
                    .await?,
            )?
        };
        if let Some(draft) = found {
            if !draft.is_draft {
                checkpoint.draft = Some(draft);
                checkpoint.advance(DraftStage::Confirming);
                return Ok(());
            }
            if draft.version.is_none() {
                return Err(EmailApiError::Conflict.into());
            }
            if !lease.delete_requested && lease.provider_id.is_some() {
                refuse_edit(
                    lease,
                    lease.base_version.as_deref(),
                    lease.base_content.as_ref(),
                    &draft,
                )?;
            }
            checkpoint.draft = Some(draft);
            if lease.delete_requested {
                checkpoint.advance(DraftStage::Deleting);
                return Ok(());
            }
            self.update(lease, checkpoint).await?;
        } else if lease.delete_requested {
            // There has never been a remote draft. No provider write is needed.
            checkpoint.advance(DraftStage::Deleting);
        } else {
            checkpoint.advance(DraftStage::Creating);
            self.repo.checkpoint_draft(lease, checkpoint).await?;
            match self
                .provider
                .create_draft(lease.mailbox, &draft_request(lease, checkpoint))
                .await
            {
                Ok(draft) => {
                    checkpoint.draft = Some(draft);
                    checkpoint.advance(DraftStage::Attachments);
                }
                Err(error) => {
                    if definitively_rejected(&error) {
                        checkpoint.advance(DraftStage::Inspect);
                        self.checkpoint_after_provider(lease, checkpoint).await?;
                    }
                    return Err(error.into());
                }
            }
        }
        Ok(())
    }

    async fn recover_creation(
        &self,
        lease: &DraftLease,
        checkpoint: &mut DraftCheckpoint,
    ) -> Result<(), MailboxError> {
        if let Some(draft) = one_draft(
            self.provider
                .find_drafts(lease.mailbox, lease.message_id)
                .await?,
        )? {
            let stage = if draft.is_draft && lease.delete_requested {
                DraftStage::Deleting
            } else if draft.is_draft {
                DraftStage::Attachments
            } else {
                DraftStage::Confirming
            };
            let still_draft = draft.is_draft;
            checkpoint.draft = Some(draft);
            checkpoint.advance(stage);
            if still_draft && !lease.delete_requested {
                // Correlation proves identity, not that another client left its
                // content untouched after creation. Bind it, then request review.
                self.repo.checkpoint_draft(lease, checkpoint).await?;
                return Err(EmailApiError::Conflict.into());
            }
            return Ok(());
        }
        if Utc::now() - checkpoint.stage_started_at >= UNCERTAIN_WAIT {
            self.fail(lease, DraftFailure::CreationUnknown, None)
                .await?;
            // The caller must not checkpoint/release a terminal result.
            return Err(MailboxError::Stale);
        }
        // A missing result is not proof that an earlier POST did not succeed.
        Ok(())
    }

    async fn update(
        &self,
        lease: &DraftLease,
        checkpoint: &mut DraftCheckpoint,
    ) -> Result<(), MailboxError> {
        let mut attempt = 1;
        loop {
            let prior = checkpoint.draft.as_ref().ok_or(MailboxError::Persistence)?;
            let observed = self
                .provider
                .get_draft(lease.mailbox, &prior.id)
                .await?
                .ok_or(EmailApiError::Conflict)?;
            if !observed.is_draft {
                checkpoint.draft = Some(observed);
                checkpoint.advance(DraftStage::Confirming);
                return Ok(());
            }
            let version = observed.version.clone().ok_or(EmailApiError::Conflict)?;
            refuse_edit_since(lease, prior, &observed)?;
            if lease.delete_requested {
                checkpoint.draft = Some(observed);
                checkpoint.advance(DraftStage::Deleting);
                return Ok(());
            }
            let id = observed.id.clone();
            checkpoint.draft = Some(observed);
            checkpoint.advance(DraftStage::Updating);
            self.repo.checkpoint_draft(lease, checkpoint).await?;
            let written = self
                .provider
                .update_draft(
                    lease.mailbox,
                    &id,
                    &draft_request(lease, checkpoint),
                    &version,
                )
                .await;
            match written {
                Ok(draft) => {
                    checkpoint.draft = Some(draft);
                    checkpoint.advance(DraftStage::Attachments);
                    return Ok(());
                }
                // A refused version means nothing was written. The next read
                // tells a moved version from an edit.
                Err(EmailApiError::Conflict) if attempt < UPDATE_ATTEMPTS => attempt += 1,
                Err(error) => return Err(error.into()),
            }
        }
    }

    async fn attach(
        &self,
        lease: &DraftLease,
        checkpoint: &mut DraftCheckpoint,
    ) -> Result<(), MailboxError> {
        let draft = checkpoint.draft.as_ref().ok_or(MailboxError::Persistence)?;
        let id = draft.id.clone();
        let observed = self
            .provider
            .get_draft(lease.mailbox, &id)
            .await?
            .ok_or(EmailApiError::Conflict)?;
        if !observed.is_draft {
            checkpoint.draft = Some(observed);
            checkpoint.advance(DraftStage::Confirming);
            return Ok(());
        }
        // Attachment writes move the version, so only the content counts here.
        let change = match draft.content() {
            Some(written) => DraftChange::of_content(&written, &observed),
            None => Some(DraftChange::Unknown),
        };
        if let Some(change) = change {
            return Err(MailboxError::DraftChanged(change));
        }
        if lease.delete_requested {
            checkpoint.draft = Some(observed);
            checkpoint.advance(DraftStage::Deleting);
            return Ok(());
        }
        if let Some(attachment) = checkpoint
            .prepared
            .removals
            .get(checkpoint.completed_removals)
        {
            use crate::models::draft_attachment_manifest::AttachmentRemoval;
            match attachment {
                AttachmentRemoval::ProviderId(attachment) => {
                    self.provider
                        .delete_attachment(
                            lease.mailbox,
                            &id,
                            &ProviderId::new(attachment.clone())?,
                        )
                        .await?;
                }
                AttachmentRemoval::ContentId(cid) => {
                    for attachment in self
                        .provider
                        .attachments(lease.mailbox, &id)
                        .await?
                        .into_iter()
                        .filter(|a| {
                            a.content_id
                                .as_deref()
                                .map(|value| value.trim_matches(['<', '>']))
                                == Some(cid.trim_matches(['<', '>']))
                        })
                    {
                        self.provider
                            .delete_attachment(lease.mailbox, &id, &attachment.id)
                            .await?;
                    }
                }
            }
            checkpoint.completed_removals += 1;
            return Ok(());
        }
        let Some(file) = checkpoint.prepared.files.get(checkpoint.completed_files) else {
            let stage = DraftStage::Ready;
            checkpoint.draft = Some(observed);
            checkpoint.advance(stage);
            return Ok(());
        };
        let attachments = self.provider.attachments(lease.mailbox, &id).await?;
        if attached(&attachments, file)? {
            checkpoint.completed_files += 1;
            checkpoint.transfer = None;
            return Ok(());
        }
        let data = self.materializer.draft_file_bytes(lease, file).await?;
        if data.len() as u64 != file.size || format!("{:x}", Sha256::digest(&data)) != file.sha256 {
            return Err(EmailApiError::Conflict.into());
        }
        let file = file.clone();
        let content = AttachmentContent {
            name: &file.name,
            content_type: &file.content_type,
            content_id: &file.content_id,
            inline: file.inline,
            data: &data,
        };
        if file.size < SMALL_ATTACHMENT_BYTES {
            if let Some(transfer) = &checkpoint.transfer {
                if Utc::now() - transfer.started_at >= UNCERTAIN_WAIT {
                    self.fail(lease, DraftFailure::AttachmentUnknown, None)
                        .await?;
                    return Err(MailboxError::Stale);
                }
                return Ok(());
            }
            checkpoint.transfer = Some(Transfer {
                index: checkpoint.completed_files,
                started_at: Utc::now(),
                session: None,
                restarts: 0,
                sent_offset: None,
            });
            self.repo.checkpoint_draft(lease, checkpoint).await?;
            match self
                .provider
                .add_attachment(lease.mailbox, &id, content)
                .await
            {
                Ok(_) => {
                    checkpoint.completed_files += 1;
                    checkpoint.transfer = None;
                }
                Err(error) => {
                    if definitively_rejected(&error) {
                        checkpoint.transfer = None;
                        self.checkpoint_after_provider(lease, checkpoint).await?;
                    }
                    return Err(error.into());
                }
            }
            return Ok(());
        }
        let session = match &checkpoint.transfer {
            Some(Transfer {
                session: Some(session),
                ..
            }) => session.clone(),
            transfer => {
                // Losing an empty session creation can orphan only an expiring upload
                // session, never a completed attachment; a fresh session is safe here.
                let restarts = transfer.as_ref().map_or(0, |transfer| transfer.restarts);
                let session = self
                    .provider
                    .create_upload(lease.mailbox, &id, content)
                    .await?;
                checkpoint.transfer = Some(Transfer {
                    index: checkpoint.completed_files,
                    started_at: Utc::now(),
                    session: Some(session),
                    restarts,
                    sent_offset: None,
                });
                return Ok(());
            }
        };
        // Microsoft documents no way to read an upload session's progress: the
        // next offset is the one its creation or its last confirmed range gave.
        let start = usize::try_from(session.next_offset).map_err(|_| EmailApiError::Conflict)?;
        if start >= data.len() {
            return Err(EmailApiError::Conflict.into());
        }
        let end = start.saturating_add(UPLOAD_RANGE_BYTES).min(data.len());
        let last = end == data.len();
        let transfer = checkpoint
            .transfer
            .as_mut()
            .ok_or(MailboxError::Persistence)?;
        let resend = transfer.sent_offset == Some(session.next_offset);
        let expired = session.expires_at <= Utc::now();
        if !resend && !expired {
            transfer.sent_offset = Some(session.next_offset);
            if last {
                // The wait for a final range whose reply was lost starts when
                // the range goes out, however long the earlier ranges took.
                transfer.started_at = Utc::now();
            }
            self.repo.checkpoint_draft(lease, checkpoint).await?;
        }
        let transfer = checkpoint
            .transfer
            .as_mut()
            .ok_or(MailboxError::Persistence)?;
        let result = if expired {
            // Its URL's credential has expired too, so Microsoft would refuse the
            // range as unauthorized, which reads as the mailbox's own sign-in.
            Err(EmailApiError::NotFound)
        } else {
            self.provider
                .upload_range(
                    lease.mailbox,
                    &session.url,
                    session.next_offset,
                    file.size,
                    &data[start..end],
                )
                .await
        };
        let error = match result {
            Ok(UploadProgress::Continue(session)) => {
                transfer.session = Some(session);
                return Ok(());
            }
            // Completion is confirmed by listing the stable Content-ID on the next step.
            Ok(UploadProgress::Complete) => return Ok(()),
            Err(error) => error,
        };
        let lost = matches!(
            error,
            EmailApiError::NotFound | EmailApiError::OutdatedCursor
        );
        let refused = matches!(
            error,
            EmailApiError::Conflict | EmailApiError::Permanent { .. }
        );
        if last && resend && (lost || refused) {
            // The final range may have been accepted before its reply was lost.
            // Give the attachment read time to converge; never upload a second
            // copy blindly.
            if Utc::now() - transfer.started_at >= UNCERTAIN_WAIT {
                self.fail(lease, DraftFailure::AttachmentUnknown, None)
                    .await?;
                return Err(MailboxError::Stale);
            }
            return Ok(());
        }
        // Until Microsoft could have the last range, a session can't have become
        // an attachment, so a fresh one is safe. A crash between a range and
        // saving its reply leaves the stored offset behind, and Microsoft refuses
        // a range it already has. A session's first range refused on its first
        // send is the request's own fault, and sign-in, permission and rate
        // limits are never about the session.
        if lost || (refused && (start > 0 || resend)) {
            if transfer.restarts < UPLOAD_RESTARTS {
                transfer.session = None;
                transfer.sent_offset = None;
                transfer.restarts += 1;
                super::telemetry::upload_restarts(transfer.restarts);
                return Ok(());
            }
            super::telemetry::upload_restarts(transfer.restarts);
            if lost {
                return Err(EmailApiError::Permanent {
                    message: format!(
                        "the attachment's upload session was lost after {UPLOAD_RESTARTS} restarts"
                    ),
                }
                .into());
            }
        }
        Err(error.into())
    }

    async fn ready(
        &self,
        lease: &DraftLease,
        checkpoint: &mut DraftCheckpoint,
    ) -> Result<(), MailboxError> {
        if lease.delete_requested {
            checkpoint.advance(DraftStage::Deleting);
            self.repo.checkpoint_draft(lease, checkpoint).await?;
            return self.repo.release_draft(lease, 0).await;
        }
        let prior = checkpoint.draft.as_ref().ok_or(MailboxError::Persistence)?;
        let observed = self
            .provider
            .get_draft(lease.mailbox, &prior.id)
            .await?
            .ok_or(EmailApiError::Conflict)?;
        if !observed.is_draft {
            checkpoint.draft = Some(observed);
            return self.repo.confirm_sent(lease, checkpoint).await;
        }
        if observed.version.is_none() {
            return Err(EmailApiError::Conflict.into());
        }
        refuse_edit_since(lease, prior, &observed)?;
        if observed.version != prior.version {
            // The fingerprint does not cover attachments, so a moved version
            // has to show that every file the person approved is still there.
            let attachments = self
                .provider
                .attachments(lease.mailbox, &observed.id)
                .await?;
            for file in &checkpoint.prepared.files {
                if !attached(&attachments, file)? {
                    return Err(EmailApiError::Conflict.into());
                }
            }
            checkpoint.draft = Some(observed);
        }
        checkpoint.advance(DraftStage::Submitting);
        checkpoint.submission_started = true;
        checkpoint.send_rejection_reason = None;
        checkpoint.send_refusal = None;
        match self.repo.start_delivery(lease, checkpoint).await? {
            DeliveryStart::NotDue => {
                checkpoint.submission_started = false;
                checkpoint.advance(DraftStage::Ready);
                self.repo.settle_draft(lease, checkpoint).await
            }
            DeliveryStart::Denied => self.fail(lease, DraftFailure::Denied, None).await,
            DeliveryStart::Started => self.submit(lease, checkpoint, false).await,
        }
    }

    /// Submit the claimed delivery. `replay` marks a delivery an earlier run
    /// already started, whose original submission may still be in flight.
    async fn submit(
        &self,
        lease: &DraftLease,
        checkpoint: &mut DraftCheckpoint,
        replay: bool,
    ) -> Result<(), MailboxError> {
        let id = &checkpoint
            .draft
            .as_ref()
            .ok_or(MailboxError::Persistence)?
            .id;
        match self.provider.submit_draft(lease.mailbox, id).await {
            Ok(SubmissionOutcome::Accepted | SubmissionOutcome::Unknown) => {
                checkpoint.advance(DraftStage::Confirming);
                self.repo.checkpoint_draft(lease, checkpoint).await?;
                self.repo.release_draft(lease, 5).await
            }
            Err(
                error @ EmailApiError::RateLimited {
                    origin: RateLimitOrigin::Local,
                    ..
                },
            ) if replay => {
                // The original submission may still hold the provider's
                // account. Stay Submitting: undoing the claim would let Undo
                // report a send that is still in flight as cancelled.
                Err(error.into())
            }
            Err(error) => {
                if matches!(
                    error,
                    EmailApiError::RateLimited {
                        origin: RateLimitOrigin::Local,
                        ..
                    }
                ) {
                    // Local admission precedes the engine's durable
                    // submission fence and all provider IO. Undo this
                    // host claim atomically; the outer retry releases
                    // the same draft for a short local backoff.
                    checkpoint.submission_started = false;
                    checkpoint.advance(DraftStage::Ready);
                    super::record_after_provider("drafts", || {
                        self.repo.defer_unsubmitted_delivery(lease, checkpoint)
                    })
                    .await?;
                    return Err(error.into());
                }
                // Definitive rejections are surfaced for a deliberate retry.
                // Anything else leaves Submitting, which resumes by replaying an
                // idempotent submission or else by reading the outcome.
                if definitively_rejected(&error) {
                    if let EmailApiError::SendRejected {
                        reason, refusal, ..
                    } = &error
                    {
                        tracing::warn!(send.failure.reason = ?reason, "Message was not submitted");
                        checkpoint.send_rejection_reason = Some(*reason);
                        checkpoint.send_refusal = *refusal;
                        // Persist the fact before terminal settlement. A crash
                        // between these writes resumes failure, never SMTP.
                        self.checkpoint_after_provider(lease, checkpoint).await?;
                    }
                    return self
                        .fail(lease, DraftFailure::SendRejected, Some(&error.into()))
                        .await;
                }
                Err(error.into())
            }
        }
    }

    async fn confirm(
        &self,
        lease: &DraftLease,
        checkpoint: &mut DraftCheckpoint,
    ) -> Result<(), MailboxError> {
        if checkpoint.send_rejection_reason.is_some() {
            return self.fail(lease, DraftFailure::SendRejected, None).await;
        }
        let prior = checkpoint.draft.as_ref().ok_or(MailboxError::Persistence)?;
        let found = match self.provider.get_draft(lease.mailbox, &prior.id).await {
            Ok(found) => found,
            Err(error) => {
                // A read outage cannot keep an uncertain send running forever.
                // Its deadline never grants permission to submit it again.
                if Utc::now() - checkpoint.stage_started_at >= UNCERTAIN_WAIT {
                    return self.fail(lease, DraftFailure::SendUnknown, None).await;
                }
                return self
                    .repo
                    .release_draft(lease, super::retry_seconds(&error))
                    .await;
            }
        };
        if let Some(draft) = found
            && !draft.is_draft
        {
            checkpoint.draft = Some(draft);
            return self.repo.confirm_sent(lease, checkpoint).await;
        }
        if Utc::now() - checkpoint.stage_started_at >= UNCERTAIN_WAIT {
            return self.fail(lease, DraftFailure::SendUnknown, None).await;
        }
        self.repo.release_draft(lease, 10).await
    }

    async fn delete(
        &self,
        lease: &DraftLease,
        checkpoint: &mut DraftCheckpoint,
    ) -> Result<(), MailboxError> {
        let Some(prior) = &checkpoint.draft else {
            return self.repo.confirm_deleted(lease).await;
        };
        let Some(draft) = self.provider.get_draft(lease.mailbox, &prior.id).await? else {
            return self.repo.confirm_deleted(lease).await;
        };
        if !draft.is_draft {
            checkpoint.draft = Some(draft);
            return self.repo.confirm_sent(lease, checkpoint).await;
        }
        refuse_edit_since(lease, prior, &draft)?;
        self.provider
            .delete_draft(
                lease.mailbox,
                &draft.id,
                draft.version.as_deref().ok_or(EmailApiError::Conflict)?,
            )
            .await?;
        self.repo.confirm_deleted(lease).await
    }
}

fn draft_request(lease: &DraftLease, checkpoint: &DraftCheckpoint) -> DraftRequest {
    DraftRequest {
        reply_to: checkpoint.prepared.reply_to.clone(),
        correlation: lease.message_id,
        revision: checkpoint.revision as u64,
        content: checkpoint.prepared.request.clone(),
    }
}

/// Refuses to write over, send or delete a draft edited since `prior`.
fn refuse_edit_since(
    lease: &DraftLease,
    prior: &ProviderDraft,
    observed: &ProviderDraft,
) -> Result<(), MailboxError> {
    refuse_edit(
        lease,
        prior.version.as_deref(),
        prior.content().as_ref(),
        observed,
    )
}

fn refuse_edit(
    lease: &DraftLease,
    prior_version: Option<&str>,
    prior: Option<&DraftContent>,
    observed: &ProviderDraft,
) -> Result<(), MailboxError> {
    if let Some(change) = DraftChange::between(prior_version, prior, observed) {
        return Err(MailboxError::DraftChanged(change));
    }
    if observed.version.as_deref() != prior_version {
        super::telemetry::draft_version_moved(lease);
    }
    Ok(())
}

/// Whether the draft holds `file` as uploaded; another file under its
/// Content-ID is a conflict.
fn attached(attachments: &[DraftAttachment], file: &DraftFile) -> Result<bool, EmailApiError> {
    let content_id = file.content_id.trim_matches(['<', '>']);
    let matches: Vec<_> = attachments
        .iter()
        .filter(|attachment| {
            attachment
                .content_id
                .as_deref()
                .map(|value| value.trim_matches(['<', '>']))
                == Some(content_id)
        })
        .collect();
    let found = match matches.as_slice() {
        [] => return Ok(false),
        [found] => found,
        _ => return Err(EmailApiError::Conflict),
    };
    // Graph's size also counts the attachment's other properties, so it
    // exceeds the byte length; only a smaller file means it changed.
    if found.size < file.size || found.name != file.name || found.inline != file.inline {
        return Err(EmailApiError::Conflict);
    }
    Ok(true)
}

/// The outcome an error settles the draft with; `None` runs it again.
fn failure(error: &MailboxError) -> Option<DraftFailure> {
    match error {
        MailboxError::DraftChanged(_) | MailboxError::Provider(EmailApiError::Conflict) => {
            Some(DraftFailure::Conflict)
        }
        MailboxError::Provider(EmailApiError::Forbidden) => Some(DraftFailure::Denied),
        MailboxError::Provider(EmailApiError::Permanent { .. }) => Some(DraftFailure::Invalid),
        _ => None,
    }
}

fn one_draft(mut drafts: Vec<ProviderDraft>) -> Result<Option<ProviderDraft>, EmailApiError> {
    if drafts.len() > 1 {
        return Err(EmailApiError::Conflict);
    }
    Ok(drafts.pop())
}

fn definitively_rejected(error: &EmailApiError) -> bool {
    matches!(
        error,
        EmailApiError::AuthRequired
            | EmailApiError::SendRejected { .. }
            | EmailApiError::Forbidden
            | EmailApiError::NotFound
            | EmailApiError::Conflict
            | EmailApiError::Permanent { .. }
            | EmailApiError::RateLimited { .. }
    )
}
