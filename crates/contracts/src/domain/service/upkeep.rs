//! What the worker does on a timer: record expiry and reminders, send queued
//! mail, and delete documents no packet kept.

use chrono::Duration;

use super::{ContractsService, internal};
use crate::domain::lifecycle;
use crate::domain::ports::{ContractsError, Delivery, Reach};

/// Times a message is tried before it is given up on.
const MAX_MAIL_ATTEMPTS: u16 = 12;
/// Minutes a packet the worker failed to handle is left alone, so packets
/// that keep failing cannot crowd out the ones behind them.
const FAILED_PACKET_MINUTES: i64 = 60;
/// Hours an imported document may wait for a packet to take it.
const UNATTACHED_HOURS: i64 = 24;

/// What one round of upkeep did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UpkeepReport {
    /// Items the round took on.
    pub claimed: u32,
    /// Items it finished.
    pub done: u32,
    /// Items that failed and will be tried again.
    pub failed: u32,
}

impl ContractsService {
    /// Record expiry and send reminders for packets that are due.
    #[tracing::instrument(
        name = "contracts.upkeep.due_packets",
        skip_all,
        fields(claimed = tracing::field::Empty, done = tracing::field::Empty, failed = tracing::field::Empty),
        err
    )]
    pub async fn run_due(&self, limit: u32) -> Result<UpkeepReport, ContractsError> {
        let due = self
            .store
            .due_packets(self.clock.now(), limit)
            .await
            .map_err(internal)?;

        let mut report = UpkeepReport::default();
        for id in due {
            report.claimed += 1;
            // Each packet is decided again under its own lock, so a packet
            // another replica just handled, or a sender just voided, is left
            // as it is.
            let outcome = self
                .transition(Reach::Any, id, |current, now| {
                    let expired = lifecycle::expire_if_due(current, now);
                    let latest = expired.as_ref().unwrap_or(current);
                    let reminded = lifecycle::remind_if_due(latest, now);
                    Ok(reminded.or(expired).unwrap_or_else(|| current.clone()))
                })
                .await;
            match outcome {
                Ok(_) => report.done += 1,
                Err(error) => {
                    report.failed += 1;
                    tracing::warn!(?error, packet_id = %id.0, "contracts packet upkeep failed");
                    let until = self.clock.now() + Duration::minutes(FAILED_PACKET_MINUTES);
                    let _ = self.store.put_off(id, until).await.inspect_err(|error| {
                        tracing::warn!(?error, packet_id = %id.0, "contracts packet could not be put off");
                    });
                }
            }
        }
        record(&report);
        Ok(report)
    }

    /// Send mail that is waiting in the outbox.
    #[tracing::instrument(
        name = "contracts.upkeep.mail",
        skip_all,
        fields(claimed = tracing::field::Empty, done = tracing::field::Empty, failed = tracing::field::Empty),
        err
    )]
    pub async fn deliver_mail(&self, limit: u32) -> Result<UpkeepReport, ContractsError> {
        let queued = self.store.claim_mail(limit).await.map_err(internal)?;

        let mut report = UpkeepReport::default();
        for mail in queued {
            report.claimed += 1;
            let (finished, undelivered) = match self.mailer.deliver(&mail.message).await {
                Ok(Delivery::Sent) => (true, false),
                Ok(Delivery::Suppressed) => {
                    tracing::info!(packet_id = %mail.packet.0, "contracts mail not sent to a suppressed address");
                    (true, true)
                }
                Err(error) => {
                    let last = mail.attempts >= MAX_MAIL_ATTEMPTS;
                    tracing::warn!(
                        ?error,
                        packet_id = %mail.packet.0,
                        attempts = mail.attempts,
                        gave_up = last,
                        "contracts mail was not sent"
                    );
                    (last, last)
                }
            };

            // Mail that will never arrive goes on the packet's record, so the
            // sender sees it and can reach the recipient another way.
            if let (true, Some(recipient)) = (undelivered, mail.message.recipient_id) {
                let noted = self
                    .transition(Reach::Any, mail.packet, move |current, now| {
                        Ok(lifecycle::record_undelivered(current, recipient, now)
                            .unwrap_or_else(|| current.clone()))
                    })
                    .await;
                if let Err(error) = noted {
                    tracing::warn!(?error, packet_id = %mail.packet.0, "undelivered contracts mail was not recorded");
                }
            }

            if !finished {
                // The claim already put the message off until its next try.
                report.failed += 1;
                continue;
            }
            match self.store.finish_mail(mail.id).await {
                Ok(()) => report.done += 1,
                Err(error) => {
                    report.failed += 1;
                    tracing::warn!(?error, packet_id = %mail.packet.0, "contracts mail stayed queued after sending");
                }
            }
        }
        record(&report);
        Ok(report)
    }

    /// Delete documents that were imported and never used, or that a packet
    /// let go of.
    #[tracing::instrument(
        name = "contracts.upkeep.documents",
        skip_all,
        fields(claimed = tracing::field::Empty, done = tracing::field::Empty, failed = tracing::field::Empty),
        err
    )]
    pub async fn clean_documents(&self, limit: u32) -> Result<UpkeepReport, ContractsError> {
        let before = self.clock.now() - Duration::hours(UNATTACHED_HOURS);
        // The record goes first: a packet can no longer take a document whose
        // record is gone, so deleting its file afterwards cannot strand one.
        let files = self
            .store
            .forget_unattached(before, limit)
            .await
            .map_err(internal)?;

        let mut report = UpkeepReport::default();
        for file_id in files {
            report.claimed += 1;
            match self.files.delete(&file_id).await {
                Ok(()) => report.done += 1,
                Err(error) => {
                    report.failed += 1;
                    tracing::warn!(?error, "contracts file left behind");
                }
            }
        }
        record(&report);
        Ok(report)
    }
}

/// Put a round's counts on its span.
fn record(report: &UpkeepReport) {
    let span = tracing::Span::current();
    span.record("claimed", report.claimed);
    span.record("done", report.done);
    span.record("failed", report.failed);
}
