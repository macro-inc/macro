//! Mail arriving in an agent teammate's mailbox: a provider delivery says
//! which message arrived; the service reads it back, screens it in code, and
//! records it once in the arrivals outbox. The relay then publishes
//! `mail.received` and wakes the agent's computer, retrying until both
//! succeed. No model sees mail the screen held back.
//!
//! A delivery is only a hint: the message is read through the mailbox's own
//! provider path and must be inbound mail in that mailbox, so a forged or
//! stale delivery wakes nobody.

#[cfg(test)]
mod test;

use chrono::{Duration, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument;
use uuid::Uuid;

use crate::domain::expectations::ExpectedDomain;
use crate::domain::models::{
    AgentMailboxError, Arrival, Disposition, IndexedMessage, InjectionRisk, MailMessage,
    MailNotice, MessageDirection, ReceivedMail,
};
use crate::domain::ports::{
    AgentWakes, ArrivalOutbox, MailChanges, MailEvents, MailProvider, ProviderError,
};

/// How many received messages one relay round takes.
pub const RELAY_BATCH: u16 = 10;
/// How long a claimed message is held from other replicas.
///
/// Covers a whole round at its slowest (each message's publish and wake
/// timing out), so no other replica takes a message still being relayed.
pub const RELAY_LEASE: Duration = Duration::minutes(5);
/// What relaying one message came to, as its span records it.
#[derive(Clone, Copy, Debug, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
enum RelayOutcome {
    /// Published (once) and woken.
    Relayed,
    /// Put off for a retry.
    Deferred,
}

/// Sender local parts that never expect an answer.
const NO_REPLY_SENDERS: &[&str] = &[
    "bounce",
    "bounces",
    "do-not-reply",
    "donotreply",
    "mailer-daemon",
    "no-reply",
    "noreply",
    "postmaster",
];

/// `Precedence` values of mail sent in bulk.
const BULK_PRECEDENCE: &[&str] = &["bulk", "junk", "list"];

/// The arrivals use cases.
pub struct MailArrivals<Outbox, Provider, Events, Wakes, Changes> {
    outbox: Outbox,
    provider: Provider,
    events: Events,
    wakes: Wakes,
    changes: Changes,
}

fn internal<Error: std::error::Error + Send + Sync + 'static>(error: Error) -> AgentMailboxError {
    AgentMailboxError::Internal(rootcause::Report::new(error).into_dynamic())
}

impl<Outbox, Provider, Events, Wakes, Changes>
    MailArrivals<Outbox, Provider, Events, Wakes, Changes>
where
    Outbox: ArrivalOutbox,
    Provider: MailProvider,
    Events: MailEvents,
    Wakes: AgentWakes,
    Changes: MailChanges,
{
    /// Compose the service.
    pub fn new(
        outbox: Outbox,
        provider: Provider,
        events: Events,
        wakes: Wakes,
        changes: Changes,
    ) -> Self {
        Self {
            outbox,
            provider,
            events,
            wakes,
            changes,
        }
    }

    /// Accept one provider delivery saying `notice` arrived. Safe to repeat:
    /// a message is recorded once. `traceparent` is the delivery's span, so
    /// the event and the agent's handling join its trace.
    #[tracing::instrument(
        name = "agent_mailbox.mail_arrived",
        skip_all,
        fields(provider.message_id = %notice.message.0, outcome, disposition, expectation_matched, injection_risk, agent_mailbox.text_from_html),
        err
    )]
    pub async fn mail_arrived(
        &self,
        notice: MailNotice,
        traceparent: Option<String>,
    ) -> Result<Arrival, AgentMailboxError> {
        let arrival = self.record(notice, traceparent).await?;
        tracing::Span::current().record("outcome", arrival.as_ref());
        Ok(arrival)
    }

    async fn record(
        &self,
        notice: MailNotice,
        traceparent: Option<String>,
    ) -> Result<Arrival, AgentMailboxError> {
        let Some(mailbox) = self
            .outbox
            .mailbox_by_provider(&notice.mailbox)
            .await
            .map_err(internal)?
        else {
            return Ok(Arrival::UnknownMailbox);
        };

        // Read back through the mailbox's own path: the delivery proves
        // nothing, the provider's answer does.
        let message = match self
            .provider
            .read_message(&notice.mailbox, &notice.message)
            .await
        {
            Ok(message) => message.readable(),
            // The provider may not serve a message it just announced; it
            // redelivers the webhook, so answer unavailable rather than drop it.
            Err(ProviderError::NotFound) => return Err(AgentMailboxError::Unavailable),
            Err(ProviderError::Unavailable | ProviderError::SendLimit) => {
                return Err(AgentMailboxError::Unavailable);
            }
            Err(ProviderError::KeyRefused) => {
                return Err(AgentMailboxError::Internal(rootcause::report!(
                    "the mail provider refused Macro's key"
                )));
            }
            Err(
                ProviderError::Rejected | ProviderError::AddressTaken | ProviderError::MailboxLimit,
            ) => {
                return Err(AgentMailboxError::Rejected);
            }
        };
        if message.mailbox != notice.mailbox || message.direction != MessageDirection::Inbound {
            return Ok(Arrival::Ignored);
        }

        // Automated mail the agent said it expects (a sign-up's code from a
        // no-reply sender) wakes it; high-risk mail stays high risk.
        // The expectation's domain goes with it, so the agent knows which
        // wait it answers.
        let screened = screen(&message);
        let expected_from_domain = if screened == Disposition::Automated {
            self.expected(&mailbox.agent, &message.from).await?
        } else {
            None
        };
        let disposition = if expected_from_domain.is_some() {
            Disposition::Wake
        } else {
            screened
        };
        let span = tracing::Span::current();
        span.record("expectation_matched", expected_from_domain.is_some());
        span.record("disposition", disposition.as_ref());
        span.record(
            "injection_risk",
            tracing::field::debug(message.injection_risk),
        );

        let received_at = message.created_at.unwrap_or_else(|| {
            tracing::warn!("provider message has no creation time; using the delivery time");
            Utc::now()
        });
        let indexed = IndexedMessage::from_read(&message, received_at);
        let mail = ReceivedMail {
            mailbox: notice.mailbox,
            message: notice.message,
            agent: mailbox.agent,
            event_id: Uuid::now_v7(),
            received_at,
            injection_risk: message.injection_risk,
            disposition,
            expected_from_domain,
            traceparent,
            published: false,
        };
        let recorded = self
            .outbox
            .record_received(&mail, &indexed)
            .await
            .map_err(internal)?;
        if !recorded {
            return Ok(Arrival::Duplicate);
        }
        // Every disposition is indexed, automated mail too, so the admins'
        // view hears of each; only the relay tells the agent.
        self.changes
            .changed(&mail.agent, std::slice::from_ref(&mail.message));
        Ok(Arrival::Recorded(disposition))
    }

    /// The domain of the agent's open expectation of mail from `sender`'s
    /// domain, if it holds one.
    async fn expected(
        &self,
        agent: &MacroUserIdStr<'_>,
        sender: &str,
    ) -> Result<Option<ExpectedDomain>, AgentMailboxError> {
        let now = Utc::now();
        let expectations = self
            .outbox
            .open_expectations(agent)
            .await
            .map_err(internal)?;
        Ok(expectations
            .into_iter()
            .find(|expectation| expectation.covers(sender, now))
            .map(|expectation| expectation.from_domain))
    }

    /// One relay round: publish `mail.received` and wake the agent for each
    /// recorded message due, marking it relayed once both succeed. A failure
    /// puts that message off and the next round retries it; a retried event
    /// may arrive twice, and the agent handles a message once.
    ///
    /// Each message is relayed in its own span, in the delivery's trace; a
    /// round with nothing due records no span of its own.
    pub async fn relay(&self) -> Result<usize, AgentMailboxError> {
        let claimed = self
            .outbox
            .claim_due(RELAY_BATCH, RELAY_LEASE)
            .await
            .map_err(internal)?;

        let mut relayed = 0;
        for mail in &claimed {
            if self.relay_one(mail).await {
                relayed += 1;
            }
        }
        Ok(relayed)
    }

    /// Relay one message under the span of the delivery that noticed it:
    /// publish once, then wake; marked relayed once the wake succeeds. A
    /// failed wake retries only the wake.
    async fn relay_one(&self, mail: &ReceivedMail) -> bool {
        let span = tracing::info_span!(
            "agent_mailbox.relay",
            provider.message_id = %mail.message.0,
            event_id = %mail.event_id,
            outcome = tracing::field::Empty,
        );
        // Parented before it starts, so the relay joins the delivery's trace.
        crate::trace_context::adopt(&span, mail.traceparent.as_deref());
        async {
            let relayed = match self.publish_and_wake(mail).await {
                Ok(()) => self.outbox.mark_relayed(mail).await.map_err(internal),
                Err(error) => {
                    tracing::warn!(error = %error, "could not relay received mail; retrying later");
                    // The relay failed whether or not the deferral is
                    // recorded; an unrecorded one is retried once the lease
                    // runs out.
                    if let Err(defer_error) = self.outbox.defer(mail).await {
                        tracing::warn!(error = %defer_error, "could not defer received mail");
                    }
                    Err(error)
                }
            };
            let outcome = if relayed.is_ok() {
                RelayOutcome::Relayed
            } else {
                RelayOutcome::Deferred
            };
            tracing::Span::current().record("outcome", outcome.as_ref());
            relayed.is_ok()
        }
        .instrument(span)
        .await
    }

    async fn publish_and_wake(&self, mail: &ReceivedMail) -> Result<(), AgentMailboxError> {
        if !mail.published {
            self.events.received(mail).await.map_err(internal)?;
            self.outbox.mark_published(mail).await.map_err(internal)?;
        }
        self.wakes.wake(&mail.agent).await.map_err(internal)
    }
}

/// Decide in code whether received mail may wake the agent. Automated mail
/// (auto-replies, bulk and list mail, no-reply senders) and mail the provider
/// rates a high prompt-injection risk never reach a model; `record` lets
/// automated mail the agent expects ([`crate::domain::expectations`]) wake it.
#[must_use]
pub fn screen(message: &MailMessage) -> Disposition {
    if message.injection_risk == InjectionRisk::High {
        return Disposition::HighRisk;
    }

    let header = |name: &str| {
        message
            .headers
            .get(name)
            .map(|value| value.trim().to_lowercase())
    };
    let auto_submitted = header("auto-submitted").is_some_and(|value| value != "no");
    let bulk = header("precedence").is_some_and(|value| BULK_PRECEDENCE.contains(&value.as_str()));
    let list =
        message.headers.contains_key("list-id") || message.headers.contains_key("list-unsubscribe");
    // `No_Reply+bounce-17@` reads as `no-reply`: lowercased, a `+` tag
    // dropped, `_` and `.` as `-`.
    let local_part = message
        .from
        .rsplit_once('@')
        .map(|(local, _)| local.trim().to_lowercase())
        .unwrap_or_default();
    let local_part = local_part
        .split_once('+')
        .map_or(local_part.as_str(), |(base, _)| base)
        .replace(['_', '.'], "-");
    let no_reply = NO_REPLY_SENDERS.contains(&local_part.as_str());

    if auto_submitted || bulk || list || no_reply {
        Disposition::Automated
    } else {
        Disposition::Wake
    }
}

/// The arrivals use case the webhook route calls.
pub trait MailArrivalUseCases: Send + Sync + 'static {
    /// See [`MailArrivals::mail_arrived`].
    fn mail_arrived(
        &self,
        notice: MailNotice,
        traceparent: Option<String>,
    ) -> impl Future<Output = Result<Arrival, AgentMailboxError>> + Send;
}

impl<Outbox, Provider, Events, Wakes, Changes> MailArrivalUseCases
    for MailArrivals<Outbox, Provider, Events, Wakes, Changes>
where
    Outbox: ArrivalOutbox,
    Provider: MailProvider,
    Events: MailEvents,
    Wakes: AgentWakes,
    Changes: MailChanges,
{
    fn mail_arrived(
        &self,
        notice: MailNotice,
        traceparent: Option<String>,
    ) -> impl Future<Output = Result<Arrival, AgentMailboxError>> + Send {
        MailArrivals::mail_arrived(self, notice, traceparent)
    }
}
