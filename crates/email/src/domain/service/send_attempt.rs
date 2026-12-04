use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{Duration, Utc};
use frecency::domain::ports::FrecencyQueryService;
use macro_event_broker::MacroEventBroker;
use macro_user_id::user_id::MacroUserIdStr;
use std::time::Instant;
use tracing::Instrument;
use uuid::Uuid;

use super::{EmailServiceImpl, draft::resolve_target_link};
use crate::domain::{
    events::{
        EmailMacroEvent, MessageSendCancelledMetadata, MessageSendQueuedMetadata, SendCancelReason,
    },
    models::{EmailErr, Link},
    ports::{EmailMessageEnqueuer, EmailRepo},
    send_attempt::{
        EmailSendRepo, EmailSendService, PreparedSend, SendAttempt, SendAttemptId,
        SendAttemptStatus, SendSnapshot,
    },
};

impl<T, U, E, CS, Eam, B> EmailSendService for EmailServiceImpl<T, U, E, CS, Eam, B>
where
    T: EmailRepo + EmailSendRepo,
    U: FrecencyQueryService,
    E: EmailMessageEnqueuer,
    CS: crm::domain::service::CrmService,
    Eam: Send + Sync,
    B: MacroEventBroker,
    anyhow::Error: From<T::Err> + From<E::Err>,
{
    #[tracing::instrument(skip_all, err)]
    async fn pending_email_sends(
        &self,
        actor: MacroUserIdStr<'static>,
        after: Option<crate::domain::send_attempt::SendAttemptCursor>,
    ) -> Result<crate::domain::send_attempt::SendAttemptPage, EmailErr> {
        use crate::domain::send_attempt::{ListedSendAttempt, SendAttemptPage};
        let inboxes = self
            .email_repo
            .inboxes_for_macro_id(actor.clone())
            .await
            .map_err(anyhow::Error::from)?;
        let ids: Vec<_> = inboxes.iter().map(|link| link.id).collect();
        let mut rows = self
            .email_repo
            .pending_send_attempts(&actor, &ids, after.as_ref())
            .await?;
        let next_cursor = if rows.len() > 50 {
            rows.truncate(50);
            rows.last().map(|(cursor, _)| cursor.clone())
        } else {
            None
        };
        let pairs: Vec<_> = rows
            .iter()
            .filter_map(|(cursor, attempt)| attempt.message_id.map(|id| (id, cursor.link_id)))
            .collect();
        let message_ids: Vec<_> = pairs.iter().map(|(id, _)| *id).collect();
        let message_links: Vec<_> = pairs.iter().map(|(_, link)| *link).collect();
        let messages = self
            .email_repo
            .send_message_rows(&message_ids, &message_links)
            .await?;
        let (senders, recipients, labels) = tokio::try_join!(
            self.email_repo.senders_by_message_ids(&message_ids),
            self.email_repo.recipients_by_message_ids(&message_ids),
            self.email_repo
                .labels_by_message_ids(&message_ids, Some(&actor)),
        )
        .map_err(anyhow::Error::from)?;
        let mut hydrated: std::collections::HashMap<_, _> = self
            .hydrate_full_messages(messages, senders, recipients, labels, true)
            .await?
            .into_iter()
            .map(|message| (message.db_id, message))
            .collect();
        let attempts = rows
            .into_iter()
            .map(|(cursor, mut attempt)| {
                attempt.message = attempt.message_id.and_then(|id| hydrated.remove(&id));
                ListedSendAttempt {
                    link_id: cursor.link_id,
                    attempt,
                }
            })
            .collect();
        Ok(SendAttemptPage {
            attempts,
            next_cursor,
        })
    }
    #[tracing::instrument(skip_all, fields(%link_id, attempt_id = %attempt_id.0), err)]
    async fn send_email(
        &self,
        actor: MacroUserIdStr<'static>,
        link_id: Uuid,
        attempt_id: SendAttemptId,
        snapshot: SendSnapshot,
    ) -> Result<SendAttempt, EmailErr> {
        let started = Instant::now();
        let (inboxes, link) = self.authorize_send(&actor, link_id).await?;
        if let Some(attempt) = self
            .read_attempt(&actor, link_id, attempt_id, Some(&snapshot))
            .await?
        {
            log_attempt_outcome("send", &attempt, started);
            return self.hydrate_send_attempt(&actor, link_id, attempt).await;
        }
        let prepare = async {
            if snapshot.message.db_id.is_none()
                || snapshot.message.to.is_empty()
                    && snapshot.message.cc.is_empty()
                    && snapshot.message.bcc.is_empty()
            {
                return Err(EmailErr::InvalidSendSnapshot(
                    "a draft handle and recipients are required".into(),
                ));
            }
            let mut input = snapshot.message.clone();
            let accessible_ids: Vec<_> = inboxes.iter().map(|link| link.id).collect();
            self.resolve_client_handles(&mut input, &accessible_ids)
                .await?;
            input.actor = Some(actor.clone());
            input.send_time = input
                .send_time
                .or_else(|| Some(Utc::now() + Duration::seconds(self.sent_undo_delay_secs.into())));
            let (message, contacts, new_thread, source_inbox) = self
                .prepare_message(&link, &inboxes, input, false, true)
                .await?;
            let restore_html = snapshot
                .restore_body_html
                .as_ref()
                .or(snapshot.message.body_html.as_ref())
                .map(|html| {
                    let html = String::from_utf8(URL_SAFE_NO_PAD.decode(html)?)?;
                    Ok::<_, EmailErr>(email_utils::sanitize_authored_html(&html))
                })
                .transpose()?;
            Ok(PreparedSend {
                source_inbox,
                undo_delay_secs: self.sent_undo_delay_secs,
                snapshot: snapshot.clone(),
                message,
                contacts,
                new_thread,
                restore_html,
                restore_text: snapshot
                    .restore_body_text
                    .clone()
                    .or_else(|| snapshot.message.body_text.clone()),
                restore_macro: snapshot
                    .restore_body_macro
                    .clone()
                    .or_else(|| snapshot.message.body_macro.clone()),
            })
        }
        .instrument(tracing::info_span!("email.send.prepare"))
        .await;
        let prepared = match prepare {
            Ok(prepared) => prepared,
            Err(error) => {
                // Another invocation can admit while this one is validating the draft.
                return match self
                    .read_attempt(&actor, link_id, attempt_id, Some(&snapshot))
                    .await?
                {
                    Some(attempt) => {
                        log_attempt_outcome("send", &attempt, started);
                        self.hydrate_send_attempt(&actor, link_id, attempt).await
                    }
                    None => Err(error),
                };
            }
        };
        let attempt = self.admit(&actor, link_id, attempt_id, prepared).await?;
        log_attempt_outcome("send", &attempt, started);
        if let (SendAttemptStatus::Accepted, Some(message_id), Some(thread_id), Some(send_time)) = (
            attempt.status,
            attempt.message_id,
            attempt.thread_id,
            attempt.send_time,
        ) && attempt.transitioned
        {
            // The database is the durable handoff. The scheduled scanner repairs a
            // failed notification; returning failure here would misstate admission.
            let delay = (send_time - Utc::now()).num_seconds().max(0) + 2;
            let notify = async {
                let _ = self
                    .enqueuer
                    .enqueue_scheduled_message(link_id, message_id, Some(delay.min(900) as i32))
                    .await
                    .map_err(anyhow::Error::from)
                    .inspect_err(|error| {
                        tracing::warn!(
                            error = ?error,
                            %message_id,
                            "send admitted; scanner will recover notification"
                        );
                    });
            };
            notify
                .instrument(tracing::info_span!("email.send.notify"))
                .await;
            self.publish_email_event(&EmailMacroEvent::message_send_queued(
                MessageSendQueuedMetadata {
                    link_id,
                    owner: link.macro_id.clone(),
                    actor: Some(actor.clone()),
                    message_id,
                    thread_id,
                    scheduled_send_at: send_time,
                    is_scheduled: snapshot.message.send_time.is_some(),
                },
            ));
        }
        self.hydrate_send_attempt(&actor, link_id, attempt).await
    }

    #[tracing::instrument(skip_all, fields(%link_id, attempt_id = %attempt_id.0), err)]
    async fn cancel_email_send(
        &self,
        actor: MacroUserIdStr<'static>,
        link_id: Uuid,
        attempt_id: SendAttemptId,
    ) -> Result<SendAttempt, EmailErr> {
        let started = Instant::now();
        let (_, link) = self.authorize_send(&actor, link_id).await?;
        let attempt = self.cancel(&actor, link_id, attempt_id).await?;
        log_attempt_outcome("cancel", &attempt, started);
        if let (SendAttemptStatus::Cancelled, Some(message_id), Some(thread_id)) =
            (attempt.status, attempt.message_id, attempt.thread_id)
            && attempt.transitioned
        {
            self.publish_email_event(&EmailMacroEvent::message_send_cancelled(
                MessageSendCancelledMetadata {
                    link_id,
                    owner: link.macro_id.clone(),
                    actor: Some(actor.clone()),
                    message_id,
                    thread_id,
                    reason: SendCancelReason::Undo,
                },
            ));
        }
        self.hydrate_send_attempt(&actor, link_id, attempt).await
    }

    #[tracing::instrument(skip_all, fields(%link_id, attempt_id = %attempt_id.0), err)]
    async fn email_send_status(
        &self,
        actor: MacroUserIdStr<'static>,
        link_id: Uuid,
        attempt_id: SendAttemptId,
    ) -> Result<Option<SendAttempt>, EmailErr> {
        self.authorize_send(&actor, link_id).await?;
        match self.read_attempt(&actor, link_id, attempt_id, None).await? {
            Some(attempt) => self
                .hydrate_send_attempt(&actor, link_id, attempt)
                .await
                .map(Some),
            None => Ok(None),
        }
    }
}

fn record_attempt_outcome(attempt: &SendAttempt) {
    let span = tracing::Span::current();
    span.record("status", tracing::field::debug(attempt.status));
    span.record("transitioned", attempt.transitioned);
}

fn log_attempt_outcome(operation: &'static str, attempt: &SendAttempt, started: Instant) {
    tracing::info!(
        event = "email_send.attempt_resolved",
        operation,
        status = ?attempt.status,
        transitioned = attempt.transitioned,
        message_id = ?attempt.message_id,
        thread_id = ?attempt.thread_id,
        send_time = ?attempt.send_time,
        duration_ms = started.elapsed().as_millis() as u64,
        "email send authority resolved before response hydration",
    );
}

impl EmailSendService for crate::domain::ports::NoOpEmailService {
    async fn pending_email_sends(
        &self,
        _: MacroUserIdStr<'static>,
        _: Option<crate::domain::send_attempt::SendAttemptCursor>,
    ) -> Result<crate::domain::send_attempt::SendAttemptPage, EmailErr> {
        Err(EmailErr::Unauthorized)
    }
    async fn send_email(
        &self,
        _: MacroUserIdStr<'static>,
        _: Uuid,
        _: SendAttemptId,
        _: SendSnapshot,
    ) -> Result<SendAttempt, EmailErr> {
        Err(EmailErr::Unauthorized)
    }
    async fn cancel_email_send(
        &self,
        _: MacroUserIdStr<'static>,
        _: Uuid,
        _: SendAttemptId,
    ) -> Result<SendAttempt, EmailErr> {
        Err(EmailErr::Unauthorized)
    }
    async fn email_send_status(
        &self,
        _: MacroUserIdStr<'static>,
        _: Uuid,
        _: SendAttemptId,
    ) -> Result<Option<SendAttempt>, EmailErr> {
        Err(EmailErr::Unauthorized)
    }
}

impl<T, U, E, CS, Eam, B> EmailServiceImpl<T, U, E, CS, Eam, B>
where
    T: EmailRepo + EmailSendRepo,
    U: FrecencyQueryService,
    E: EmailMessageEnqueuer,
    CS: crm::domain::service::CrmService,
    anyhow::Error: From<T::Err>,
{
    /// The actor's inboxes and the one this send belongs to, if the actor may
    /// send from it.
    #[tracing::instrument(name = "email.send.authorize", skip_all, err)]
    async fn authorize_send(
        &self,
        actor: &MacroUserIdStr<'static>,
        link_id: Uuid,
    ) -> Result<(Vec<Link>, Link), EmailErr> {
        let inboxes = self
            .email_repo
            .inboxes_for_macro_id(actor.clone())
            .await
            .map_err(anyhow::Error::from)?;
        let link = resolve_target_link(&inboxes, Some(link_id), actor)?.clone();
        Ok((inboxes, link))
    }

    /// The attempt stored for this send, if one was admitted or cancelled.
    #[tracing::instrument(
        name = "email.send.read_attempt",
        skip_all,
        fields(found = tracing::field::Empty),
        err
    )]
    async fn read_attempt(
        &self,
        actor: &MacroUserIdStr<'_>,
        link_id: Uuid,
        attempt_id: SendAttemptId,
        snapshot: Option<&SendSnapshot>,
    ) -> Result<Option<SendAttempt>, EmailErr> {
        let attempt = self
            .email_repo
            .read_send_attempt(actor, link_id, attempt_id, snapshot)
            .await?;
        tracing::Span::current().record("found", attempt.is_some());
        Ok(attempt)
    }

    /// Commits the send, or returns the attempt another request admitted.
    #[tracing::instrument(
        name = "email.send.admit",
        skip_all,
        fields(status = tracing::field::Empty, transitioned = tracing::field::Empty),
        err
    )]
    async fn admit(
        &self,
        actor: &MacroUserIdStr<'_>,
        link_id: Uuid,
        attempt_id: SendAttemptId,
        prepared: PreparedSend,
    ) -> Result<SendAttempt, EmailErr> {
        let attempt = self
            .email_repo
            .admit_send(actor, link_id, attempt_id, prepared)
            .await?;
        record_attempt_outcome(&attempt);
        Ok(attempt)
    }

    /// Revokes the send, or returns the attempt as delivery left it.
    #[tracing::instrument(
        name = "email.send.cancel",
        skip_all,
        fields(status = tracing::field::Empty, transitioned = tracing::field::Empty),
        err
    )]
    async fn cancel(
        &self,
        actor: &MacroUserIdStr<'_>,
        link_id: Uuid,
        attempt_id: SendAttemptId,
    ) -> Result<SendAttempt, EmailErr> {
        let attempt = self
            .email_repo
            .cancel_send(actor, link_id, attempt_id)
            .await?;
        record_attempt_outcome(&attempt);
        Ok(attempt)
    }

    #[tracing::instrument(name = "email.send.hydrate_response", skip_all, err)]
    async fn hydrate_send_attempt(
        &self,
        actor: &MacroUserIdStr<'_>,
        link: Uuid,
        mut attempt: SendAttempt,
    ) -> Result<SendAttempt, EmailErr> {
        let Some(message_id) = attempt.message_id else {
            return Ok(attempt);
        };
        let Some(row) = self.email_repo.send_message_row(link, message_id).await? else {
            return Ok(attempt);
        };
        let ids = [message_id];
        let (senders, recipients, labels) = tokio::try_join!(
            self.email_repo.senders_by_message_ids(&ids),
            self.email_repo.recipients_by_message_ids(&ids),
            self.email_repo.labels_by_message_ids(&ids, Some(actor)),
        )
        .map_err(anyhow::Error::from)?;
        attempt.message = self
            .hydrate_full_messages(vec![row], senders, recipients, labels, true)
            .await?
            .pop();
        Ok(attempt)
    }
}
