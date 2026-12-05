//! Durable SMTP admission and replayable post-send effects.
use super::*;

/// Where a sent message lives while the account has no Sent folder.
const VIRTUAL_SENT: &str = "virtual:sent";
const SENT_EFFECTS_BUDGET: std::time::Duration = std::time::Duration::from_secs(45);

impl Engine {
    pub(super) async fn reconcile_submission(
        &self,
        a: &mut Account,
        credentials: &Credentials,
        id: &MessageId,
    ) -> Result<(), Error> {
        let draft = a.state.drafts.get(id).ok_or(Error::NotFound)?;
        if draft.submission != Some(SubmissionOutcome::Unknown) {
            return Ok(());
        }
        let send: SendRequest = serde_json::from_value(
            draft
                .frozen_content
                .as_ref()
                .unwrap_or(&draft.input.content)
                .clone(),
        )
        .map_err(|_| Error::Invalid)?;
        let message_id = send.message_id.as_ref().ok_or(Error::Invalid)?;
        let mime = send.build_mime().map_err(|_| Error::Invalid)?;
        // Reconcile exactly the requested attempt. Another unconfirmed draft
        // must not hide its Sent evidence or monopolize background copy work.
        if self
            .transport
            .save_sent(credentials, message_id, &mime, None)
            .await?
            == SentCopy::Copied
        {
            let draft = a.state.drafts.get_mut(id).ok_or(Error::NotFound)?;
            record_acceptance(draft);
            draft.sent_copy_pending = false;
            project_acceptance(a, id, &mime)?;
            if let Some(draft) = a.state.drafts.get_mut(id) {
                retain_sent_identity(draft);
            }
            self.repository.save(a).await?;
        }
        Ok(())
    }

    pub(super) async fn reconcile_sent_after_sync(
        &self,
        a: &mut Account,
        stopped: &CancellationToken,
    ) {
        // The snapshot and its notification already settled. Sent-copy work
        // has its own bounded budget and may be recovered on a later round.
        let result = tokio::select! {
            biased;
            _ = stopped.cancelled() => return,
            result = tokio::time::timeout(SENT_EFFECTS_BUDGET, self.reconcile_sent(a)) => result,
        };
        match result {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!(?error, "IMAP post-send effects remain pending"),
            Err(_) => tracing::warn!("IMAP post-send effects exceeded their budget"),
        }
    }

    #[tracing::instrument(skip_all, name = "imap.sent_effects", fields(imap.sent_copy.state = tracing::field::Empty), err)]
    pub(super) async fn reconcile_sent(&self, a: &mut Account) -> Result<(), Error> {
        use std::ops::Bound::{Excluded, Included, Unbounded};

        let cursor = a.state.sent_effects_cursor.as_ref().map(MessageId::as_str);
        let start = cursor.map_or(Unbounded, Excluded);
        let id = a
            .state
            .drafts
            .range::<str, _>((start, Unbounded))
            .chain(cursor.into_iter().flat_map(|cursor| {
                a.state
                    .drafts
                    .range::<str, _>((Unbounded, Included(cursor)))
            }))
            .find(|(_, draft)| {
                (draft.sent_copy_pending || draft.answered_pending)
                    && draft.submission == Some(SubmissionOutcome::Accepted)
            })
            .map(|(id, _)| id.clone());
        let Some(id) = id else {
            return Ok(());
        };
        // Commit the cursor before parsing or provider IO, so a corrupt
        // record or timeout cannot keep the next accepted draft waiting.
        if a.state.sent_effects_cursor.as_ref() != Some(&id) {
            a.state.sent_effects_cursor = Some(id.clone());
            self.repository.save_health(a).await?;
        }
        let credentials = self
            .cipher
            .decrypt(a.binding.link_id, &a.user_id, &a.ciphertext)
            .await?;
        let draft = a.state.drafts.get(&id).ok_or(Error::NotFound)?;
        if draft.sent_copy_pending {
            let frozen = match &draft.frozen_content {
                Some(content) => content.clone(),
                None => self
                    .repository
                    .frozen_submission(a, &id)
                    .await?
                    .ok_or(Error::Invalid)?,
            };
            let send: SendRequest = serde_json::from_value(frozen).map_err(|_| Error::Invalid)?;
            let message_id = send.message_id.clone().ok_or(Error::Invalid)?;
            let mime = send.build_mime().map_err(|_| Error::Invalid)?;
            if a.state
                .drafts
                .get(&id)
                .is_some_and(|draft| draft.sent_projection_pending)
            {
                // The submission committed its acceptance alone; store the
                // synthetic Sent message it still owes before any copy work.
                project_acceptance(a, &id, &mime)?;
                self.repository.save(a).await?;
            }
            let attempted = a
                .state
                .drafts
                .get(&id)
                .is_some_and(|draft| draft.sent_copy_attempted);
            let mut gate = AttemptGate {
                repository: self.repository.as_ref(),
                account: a,
                id: &id,
                opened: false,
            };
            let result = self
                .transport
                .save_sent(
                    &credentials,
                    &message_id,
                    &mime,
                    (!attempted).then_some(&mut gate as &mut dyn AppendGate),
                )
                .await;
            let opened = gate.opened;
            let unresolved = attempted || opened;
            let state = match result {
                Ok(SentCopy::Copied | SentCopy::NoSentFolder) => {
                    if let Some(draft) = a.state.drafts.get_mut(&id) {
                        draft.sent_copy_pending = false;
                        draft.sent_copy_attempted = false;
                        retain_sent_identity(draft);
                    }
                    self.repository.save(a).await?;
                    "saved"
                }
                Ok(outcome @ (SentCopy::AppendRefused | SentCopy::AppendNotSent)) => {
                    // A tagged NO or BAD, or a command never written, stored
                    // nothing, so the next round may APPEND again.
                    if let Some(draft) = a.state.drafts.get_mut(&id) {
                        draft.sent_copy_attempted = false;
                    }
                    self.repository.save(a).await?;
                    if outcome == SentCopy::AppendRefused {
                        tracing::warn!("IMAP server refused the Sent copy; it will be retried");
                        "refused"
                    } else {
                        tracing::warn!("IMAP Sent copy was never sent; it will be retried");
                        "not_sent"
                    }
                }
                Ok(SentCopy::NotFound) if unresolved => "unresolved",
                Ok(SentCopy::NotFound) => "pending",
                Err(error) if unresolved => {
                    tracing::warn!(?error, "IMAP sent copy outcome is unresolved");
                    "unresolved"
                }
                Err(error) => {
                    tracing::warn!(?error, "IMAP sent copy remains pending");
                    "pending"
                }
            };
            tracing::Span::current().record("imap.sent_copy.state", state);
            if state == "unresolved" {
                // APPEND may have stored the copy without acknowledging it.
                // Only an exact search can settle it; never APPEND again.
                tracing::warn!(
                    imap.sent_copy.state = state,
                    "IMAP sent copy is unresolved after an uncertain APPEND"
                );
            }
        }
        let reply = a
            .state
            .drafts
            .get(&id)
            .filter(|d| d.answered_pending)
            .and_then(|d| d.input.reply_to.clone());
        if let Some(reply) = reply {
            let location = a
                .state
                .locations
                .iter()
                .find(|l| l.message_id == reply && l.uid.is_some())
                .cloned();
            let result = if let Some(location) = location {
                let folder = a
                    .state
                    .folders
                    .get(&location.folder_id)
                    .ok_or(Error::NotFound)?;
                self.transport
                    .apply(
                        &credentials,
                        &folder.path,
                        location.uid_validity.ok_or(Error::ConnectionUnavailable)?,
                        location.uid.ok_or(Error::ConnectionUnavailable)?,
                        RemoteAction::Flag {
                            flag: "\\Answered".into(),
                            enabled: true,
                        },
                    )
                    .await
                    .map_err(ApplyError::into_error)
                    .map(|_| ())
            } else if a.state.messages.contains_key(&reply) {
                Err(Error::ConnectionUnavailable)
            } else {
                Ok(())
            };
            match result {
                Ok(()) => {
                    if let Some(draft) = a.state.drafts.get_mut(&id) {
                        draft.answered_pending = false;
                    }
                    self.repository.save(a).await?;
                }
                Err(error) => tracing::warn!(?error, "IMAP answered flag remains pending"),
            }
        }
        Ok(())
    }
    #[tracing::instrument(skip_all, name = "imap.submit", fields(smtp.renew_failures = tracing::field::Empty, smtp.penalty_applied = tracing::field::Empty), err)]
    pub(super) async fn submit_leased(
        &self,
        a: &mut Account,
        id: &MessageId,
        submission_deadline: tokio::time::Instant,
    ) -> Result<SubmissionOutcome, Error> {
        let draft = a.state.drafts.get(id).ok_or(Error::NotFound)?;
        if let Some(outcome) = &draft.submission {
            return Ok(outcome.clone());
        }
        if self.shutdown.is_cancelled() {
            return self.submission_during_shutdown(a.binding, id).await;
        }
        if a.state
            .send_penalty_until
            .is_some_and(|until| until > Utc::now())
        {
            return Err(Error::ConnectionUnavailable);
        }
        let day = Utc::now().date_naive();
        if a.state.send_day != Some(day) {
            a.state.send_day = Some(day);
            a.state.sends_today = 0;
        }
        if a.state.sends_today >= 500 {
            return Err(Error::Throttled);
        }

        let mut send: SendRequest = serde_json::from_value(
            draft
                .frozen_content
                .as_ref()
                .unwrap_or(&draft.input.content)
                .clone(),
        )
        .map_err(|_| Error::Invalid)?;
        let c = self
            .cipher
            .decrypt(a.binding.link_id, &a.user_id, &a.ciphertext)
            .await?;
        if !send.from.email.eq_ignore_ascii_case(&c.email) {
            return Err(Error::Forbidden);
        }
        let recipients = send
            .message
            .to
            .iter()
            .flatten()
            .chain(send.message.cc.iter().flatten())
            .chain(send.message.bcc.iter().flatten())
            .map(|c| c.email.clone())
            .collect::<Vec<_>>();
        if recipients.is_empty() || recipients.len() > 100 {
            return Err(Error::Invalid);
        }
        let message_id = send
            .message_id
            .clone()
            .unwrap_or_else(|| format!("{}@macro.email", draft.input.correlation));
        send.message_id = Some(message_id.clone());
        if draft.frozen_content.is_none() {
            for attachment in draft.attachments.values() {
                let bytes = STANDARD
                    .decode(&attachment.data_base64)
                    .map_err(|_| Error::Invalid)?;
                send.message
                    .attachments
                    .get_or_insert_with(Vec::new)
                    .push(models_attachment(attachment, bytes));
            }
        }
        let mime = send.build_mime().map_err(|_| Error::Invalid)?;
        if mime.len() > 25 * 1024 * 1024 {
            return Err(Error::Invalid);
        }
        let frozen_input = serde_json::to_value(&send).map_err(|_| Error::Invalid)?;
        if self.shutdown.is_cancelled() {
            return self.submission_during_shutdown(a.binding, id).await;
        }
        let draft = a.state.drafts.get_mut(id).ok_or(Error::NotFound)?;
        draft.input.content["message_id"] = Value::String(message_id.clone());
        draft.frozen_content = Some(frozen_input);
        a.state.sends_today = a.state.sends_today.saturating_add(1);
        // Freeze the approved content and its Message-ID first, with no
        // outcome. Until the fence before the terminating dot commits Unknown,
        // the peer cannot accept the message, so a crash leaves a submission
        // the host may replay with the same identity.
        self.repository.save(a).await?;
        let mut renew_failures = 0_u64;
        let (transport_result, recorded) = {
            let account = tokio::sync::Mutex::new(&mut *a);
            let accepting = std::sync::atomic::AtomicBool::new(false);
            let mut fence = EngineFence {
                repository: self.repository.as_ref(),
                account: &account,
                id,
                shutdown: &self.shutdown,
                accepting: &accepting,
                recorded: Recorded::Nothing,
            };
            // Shutdown leaves the submission `shutdown_drain` to finish, so
            // the host exits inside its stop timeout.
            let drained = async {
                self.shutdown.cancelled().await;
                tokio::time::sleep(self.shutdown_drain).await;
            };
            let result = {
                let submission = self.transport.submit(
                    &c,
                    &send.from.email,
                    &recipients,
                    &mime,
                    submission_deadline,
                    &mut fence,
                );
                // Renewal is a separate polled future: database waits must never
                // stop SMTP IO or its absolute deadline from being polled.
                let heartbeat = renew_during_submission(
                    self.repository.as_ref(),
                    &account,
                    &mut renew_failures,
                );
                tokio::pin!(submission, heartbeat, drained);
                let mut past_drain = false;
                loop {
                    tokio::select! {
                        result = &mut submission => break Some(result),
                        never = &mut heartbeat => match never {},
                        () = &mut drained, if !past_drain => {
                            // A 250 is being saved: the acceptance commits
                            // first, within its own bounded attempts.
                            if accepting.load(std::sync::atomic::Ordering::Acquire) {
                                past_drain = true;
                                continue;
                            }
                            break None;
                        }
                    }
                }
            };
            (result, fence.recorded)
        };
        let Some(transport_result) = transport_result else {
            // Dropping the submission closes the socket. Before the fence no
            // terminator was sent, so the host replays the same frozen
            // submission elsewhere; after it the outcome stays Unknown.
            tracing::warn!(smtp.recorded = ?recorded, "SMTP submission stopped at the shutdown drain");
            return match recorded {
                Recorded::Nothing => Err(Error::ShuttingDown),
                Recorded::Unknown => Ok(SubmissionOutcome::Unknown),
                Recorded::Accepted => Ok(SubmissionOutcome::Accepted),
            };
        };
        tracing::Span::current().record("smtp.renew_failures", renew_failures);
        let deadline_exceeded = transport_result
            .as_ref()
            .is_ok_and(|result| result.deadline_exceeded);
        if deadline_exceeded {
            a.state.send_penalty_until = Some(Utc::now() + Duration::minutes(10));
        }
        // Errors and refusals happen before the terminator: nothing was
        // submitted and no outcome was committed.
        let outcome = transport_result?.outcome;
        if matches!(outcome, SubmissionOutcome::Rejected { .. }) {
            // Rejection is returned to the caller, never persisted as a new
            // submission vocabulary: older binaries must still read this draft.
            return Ok(outcome);
        }
        if recorded == Recorded::Nothing {
            // The transport must pass the fence before reporting an outcome.
            // Should it not, the outcome may still follow a terminator: keep
            // it sticky rather than leave the draft replayable.
            tracing::error!("SMTP transport reported an outcome without its fence");
            if let Some(draft) = a.state.drafts.get_mut(id) {
                if outcome == SubmissionOutcome::Accepted {
                    record_acceptance(draft);
                } else {
                    draft.submission = Some(SubmissionOutcome::Unknown);
                }
            }
        }
        if outcome == SubmissionOutcome::Accepted {
            project_acceptance(a, id, &mime)?;
        }
        let settled = self.repository.save(a).await;
        if let Err(error) = settled {
            if recorded == Recorded::Accepted {
                // The acceptance is durable; post-send effects replay the
                // projection on the next round.
                tracing::warn!(?error, "IMAP Sent projection deferred to post-send effects");
            } else {
                // SMTP has accepted the message or may have done so. A failed
                // final save cannot undo delivery or clear the committed fence.
                tracing::warn!(?error, "IMAP submission outcome requires confirmation");
                return Ok(SubmissionOutcome::Unknown);
            }
        }
        if deadline_exceeded {
            tracing::Span::current().record("smtp.penalty_applied", true);
        }
        if outcome == SubmissionOutcome::Accepted {
            self.wake_account(a.binding.link_id);
        }
        Ok(outcome)
    }
}

/// What the fence committed for this submission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Recorded {
    Nothing,
    Unknown,
    Accepted,
}

/// Commits the submission outcome at the two SMTP points that decide it: the
/// terminating dot and the final 250. Shares the account with the lease
/// heartbeat, so a renewal never uses a revision the fence has moved past.
struct EngineFence<'a, 'b> {
    repository: &'a dyn Repository,
    account: &'a tokio::sync::Mutex<&'b mut Account>,
    id: &'a MessageId,
    shutdown: &'a CancellationToken,
    /// Set once a 250 arrives, so the shutdown drain lets its save finish.
    accepting: &'a std::sync::atomic::AtomicBool,
    recorded: Recorded,
}

const ACCEPTANCE_SAVE_ATTEMPTS: u32 = 3;

#[async_trait::async_trait]
impl SubmissionFence for EngineFence<'_, '_> {
    async fn before_terminator(&mut self) -> Result<(), Error> {
        // A stopping engine sends no new terminator; the host replays the
        // submission on another instance.
        if self.shutdown.is_cancelled() {
            return Err(Error::ShuttingDown);
        }
        let mut account = self.account.lock().await;
        let draft = account
            .state
            .drafts
            .get_mut(self.id)
            .ok_or(Error::NotFound)?;
        // This sticky tombstone is committed under the distributed fence
        // BEFORE the terminating dot. The save rechecks the command lease, both
        // generations and the revision: a successor that took the lease sees
        // no outcome and may submit, so this attempt must not.
        draft.submission = Some(SubmissionOutcome::Unknown);
        if let Err(error) = self.repository.save(&mut account).await {
            if let Some(draft) = account.state.drafts.get_mut(self.id) {
                draft.submission = None;
            }
            return Err(error);
        }
        self.recorded = Recorded::Unknown;
        Ok(())
    }

    async fn accepted(&mut self) {
        self.accepting
            .store(true, std::sync::atomic::Ordering::Release);
        let mut account = self.account.lock().await;
        let Some(draft) = account.state.drafts.get_mut(self.id) else {
            return;
        };
        record_acceptance(draft);
        for attempt in 0..ACCEPTANCE_SAVE_ATTEMPTS {
            match self.repository.save(&mut account).await {
                Ok(()) => {
                    self.recorded = Recorded::Accepted;
                    return;
                }
                // The lease or revision moved: another save cannot succeed.
                Err(Error::Conflict) => break,
                Err(error) => {
                    tracing::warn!(?error, attempt, "IMAP acceptance save failed; retrying");
                    tokio::time::sleep(std::time::Duration::from_millis(250 << attempt)).await;
                }
            }
        }
        tracing::warn!("IMAP acceptance was not recorded; the submission stays Unknown");
    }
}

/// Opens APPEND by committing `sent_copy_attempted` immediately before it.
struct AttemptGate<'a> {
    repository: &'a dyn Repository,
    account: &'a mut Account,
    id: &'a MessageId,
    opened: bool,
}

#[async_trait::async_trait]
impl AppendGate for AttemptGate<'_> {
    async fn open(&mut self) -> Result<(), Error> {
        let draft = self
            .account
            .state
            .drafts
            .get_mut(self.id)
            .ok_or(Error::NotFound)?;
        draft.sent_copy_attempted = true;
        if let Err(error) = self.repository.save(self.account).await {
            if let Some(draft) = self.account.state.drafts.get_mut(self.id) {
                draft.sent_copy_attempted = false;
            }
            return Err(error);
        }
        self.opened = true;
        Ok(())
    }
}

/// Commit SMTP acceptance alone: the smallest write that proves delivery.
fn record_acceptance(draft: &mut DraftState) {
    draft.submission = Some(SubmissionOutcome::Accepted);
    draft.draft.is_draft = false;
    draft.sent_copy_pending = true;
    draft.sent_projection_pending = true;
    draft.answered_pending = draft.input.reply_to.is_some();
}

/// Store the synthetic Sent message for an accepted submission.
fn project_acceptance(a: &mut Account, id: &MessageId, mime: &[u8]) -> Result<(), Error> {
    let draft = a.state.drafts.get_mut(id).ok_or(Error::NotFound)?;
    draft.sent_projection_pending = false;
    let conversation = draft.draft.conversation_id.clone();
    let correlation = draft.input.correlation;
    let folder = a
        .state
        .folders
        .values()
        .find(|f| f.folder.role == FolderRole::Sent)
        .map(|f| f.folder.id.clone());
    let folder = match folder {
        Some(folder) => folder,
        None => FolderId::new(VIRTUAL_SENT)?,
    };
    a.state.messages.insert(
        id.clone(),
        Message {
            id: id.clone(),
            thread_id: conversation,
            folder_id: folder,
            flags: vec!["\\Seen".into()],
            tags: Vec::new(),
            version: format!("sent:{correlation}"),
            mime_base64: STANDARD.encode(mime),
            source_complete: true,
            classification: None,
            received_at: Utc::now(),
            size: u32::try_from(mime.len()).map_err(|_| Error::Invalid)?,
            is_sent: true,
            draft_correlation: Some(correlation),
        },
    );
    Ok(())
}
/// The provider's Sent copy of an app-sent draft arrived. The exact Message-ID
/// stays for later association; frozen content is retired.
pub(super) fn accept_sent_copy(draft: &mut DraftState) {
    let newly_accepted = draft.submission != Some(SubmissionOutcome::Accepted);
    draft.submission = Some(SubmissionOutcome::Accepted);
    draft.draft.is_draft = false;
    if newly_accepted {
        draft.answered_pending = draft.input.reply_to.is_some();
    }
    // The provider's copy is the Sent message; no synthetic one is owed.
    draft.sent_projection_pending = false;
    if newly_accepted || draft.sent_copy_pending || draft.frozen_content.is_some() {
        draft.sent_copy_pending = false;
        draft.sent_copy_attempted = false;
        retain_sent_identity(draft);
    }
}

pub(super) fn retain_sent_identity(draft: &mut DraftState) {
    let frozen = draft.frozen_content.take();
    let message_id = frozen
        .as_ref()
        .unwrap_or(&draft.input.content)
        .get("message_id");
    draft.input.content = serde_json::json!({"message_id": message_id});
}

async fn renew_during_submission(
    repository: &dyn Repository,
    account: &tokio::sync::Mutex<&mut Account>,
    failures: &mut u64,
) -> std::convert::Infallible {
    let interval = std::time::Duration::from_secs(60);
    let mut heartbeat = tokio::time::interval_at(tokio::time::Instant::now() + interval, interval);
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        heartbeat.tick().await;
        match tokio::time::timeout(std::time::Duration::from_secs(10), async {
            repository.renew(*account.lock().await).await
        })
        .await
        {
            Ok(Ok(())) => continue,
            Ok(Err(error)) => {
                tracing::warn!(?error, "SMTP lease renewal failed; submission continues")
            }
            Err(_) => tracing::warn!("SMTP lease renewal timed out; submission continues"),
        }
        *failures = failures.saturating_add(1);
    }
}
