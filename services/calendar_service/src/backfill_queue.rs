//! Calendar's own backfill queue: message type and SQS enqueue client.
//!
//! Calendar keeps a queue and message type separate from the shared email
//! backfill queue so its sync deploy lifecycle is independent of email.

use aws_sdk_sqs::types::SendMessageBatchRequestEntry;
use uuid::Uuid;

/// A delivery on the calendar backfill queue. The `kind` tag mirrors the
/// `calendar_backfill_jobs.kind` column so new provider kinds slot in without
/// changing the transport.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CalendarBackfillMessage {
    /// Run a Google Calendar backfill for a connected inbox.
    GoogleCalendar {
        /// Connected inbox whose grant authorizes the sync.
        link_id: Uuid,
        /// Durable calendar backfill job id.
        calendar_job_id: Uuid,
    },
}

/// SQS client scoped to the calendar backfill queue.
#[derive(Clone)]
pub struct CalendarBackfillQueueClient {
    client: aws_sdk_sqs::Client,
    queue_url: String,
}

impl CalendarBackfillQueueClient {
    /// Construct the client over an SQS client and the resolved queue name/URL.
    pub fn new(client: aws_sdk_sqs::Client, queue_url: impl Into<String>) -> Self {
        Self {
            client,
            queue_url: queue_url.into(),
        }
    }

    /// Publish up to [`MAX_BATCH`] messages in one request, each under an id
    /// unique within the batch, and report what SQS did with each.
    #[tracing::instrument(skip_all, fields(message_count = messages.len()), err)]
    pub async fn enqueue_batch(
        &self,
        messages: &[(Uuid, CalendarBackfillMessage)],
    ) -> anyhow::Result<BatchOutcome> {
        anyhow::ensure!(
            messages.len() <= MAX_BATCH,
            "SQS takes at most {MAX_BATCH} messages a batch, got {}",
            messages.len()
        );
        if messages.is_empty() {
            return Ok(BatchOutcome::default());
        }
        let entries = messages
            .iter()
            .map(|(id, message)| {
                Ok(SendMessageBatchRequestEntry::builder()
                    .id(id.to_string())
                    .message_body(serde_json::to_string(message)?)
                    .build()?)
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        let result = self
            .client
            .send_message_batch()
            .queue_url(&self.queue_url)
            .set_entries(Some(entries))
            .send()
            .await?;
        let accepted = result
            .successful()
            .iter()
            .map(|entry| Uuid::parse_str(entry.id()))
            .collect::<Result<_, _>>()?;
        let rejected = result
            .failed()
            .iter()
            .map(|entry| {
                Ok(RejectedMessage {
                    id: Uuid::parse_str(entry.id())?,
                    code: entry.code().to_owned(),
                    retryable: !entry.sender_fault(),
                })
            })
            .collect::<anyhow::Result<_>>()?;
        Ok(BatchOutcome { accepted, rejected })
    }
}

/// The most messages SQS accepts in one `SendMessageBatch`.
pub const MAX_BATCH: usize = 10;

/// What SQS did with each message of one batch, by the id it was sent under.
#[derive(Debug, Default)]
pub struct BatchOutcome {
    /// Messages SQS accepted.
    pub accepted: Vec<Uuid>,
    /// Messages SQS did not take.
    pub rejected: Vec<RejectedMessage>,
}

/// A message SQS did not take.
#[derive(Debug)]
pub struct RejectedMessage {
    /// The id the message was sent under.
    pub id: Uuid,
    /// SQS's error code.
    pub code: String,
    /// The failure was on SQS's side, so a later send may succeed; otherwise
    /// SQS refused the message itself and sending it again cannot.
    pub retryable: bool,
}
