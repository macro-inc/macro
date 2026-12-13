use crate::{MAX_BATCH_SIZE, SQS};
use anyhow::Context;
use aws_sdk_sqs::types::SendMessageBatchRequestEntry;
use email_types::gmail::gmail_ops::GmailOpsPubsubMessage;
use email_types::gmail::inbox_sync::InboxSyncPubsubMessage;

impl SQS {
    pub fn gmail_inbox_sync_queue(mut self, gmail_inbox_sync_queue: &str) -> Self {
        self.gmail_inbox_sync_queue = Some(gmail_inbox_sync_queue.to_string());
        self
    }

    pub fn gmail_inbox_sync_retry_queue(mut self, gmail_inbox_sync_retry_queue: &str) -> Self {
        self.gmail_inbox_sync_retry_queue = Some(gmail_inbox_sync_retry_queue.to_string());
        self
    }

    pub fn gmail_ops_queue(mut self, gmail_ops_queue: &str) -> Self {
        self.gmail_ops_queue = Some(gmail_ops_queue.to_string());
        self
    }

    pub fn gmail_ops_retry_queue(mut self, gmail_ops_retry_queue: &str) -> Self {
        self.gmail_ops_retry_queue = Some(gmail_ops_retry_queue.to_string());
        self
    }

    /// Sends a notification message to the Gmail inbox sync queue
    #[tracing::instrument(skip(self))]
    pub async fn enqueue_gmail_inbox_sync_notification(
        &self,
        message: InboxSyncPubsubMessage,
    ) -> anyhow::Result<()> {
        if let Some(gmail_inbox_sync_queue) = &self.gmail_inbox_sync_queue {
            return enqueue_notification(&self.inner, gmail_inbox_sync_queue, &message, None).await;
        }
        anyhow::bail!("gmail_inbox_sync_queue is not configured")
    }

    /// Sends notification messages to the Gmail inbox sync queue in SQS batches
    /// of up to 10 entries. On an error some earlier batches may have been accepted.
    #[tracing::instrument(skip(self, messages), fields(message_count = messages.len()), err)]
    pub async fn enqueue_gmail_inbox_sync_notifications_batch(
        &self,
        messages: &[InboxSyncPubsubMessage],
    ) -> anyhow::Result<()> {
        let Some(gmail_inbox_sync_queue) = &self.gmail_inbox_sync_queue else {
            anyhow::bail!("gmail_inbox_sync_queue is not configured")
        };

        if messages.is_empty() {
            return Ok(());
        }

        let context = crate::email::trace_context::attribute();
        for chunk in messages.chunks(MAX_BATCH_SIZE) {
            let mut entries = Vec::with_capacity(chunk.len());
            for (index, message) in chunk.iter().enumerate() {
                let mut entry = SendMessageBatchRequestEntry::builder()
                    .id(index.to_string())
                    .message_body(serde_json::to_string(message)?);
                // A batch can be thousands of history items from one
                // lifecycle effect: each delivery links to it rather than
                // joining its trace.
                if let Some(context) = &context {
                    entry = entry.message_attributes(
                        crate::email::trace_context::LINK_ATTRIBUTE,
                        context.clone(),
                    );
                }
                entries.push(entry.build().context("Failed to build batch entry")?);
            }

            let result = self
                .inner
                .send_message_batch()
                .queue_url(gmail_inbox_sync_queue)
                .set_entries(Some(entries))
                .send()
                .await
                .context("Failed to send gmail inbox sync batch")?;

            let failed = result.failed();
            if let Some(first_failure) = failed.first() {
                tracing::error!(
                    failed_count = failed.len(),
                    failure_code = first_failure.code(),
                    "Partial failure in gmail inbox sync batch send"
                );
                anyhow::bail!(
                    "Partial batch failure: {} of {} messages failed to send ({})",
                    failed.len(),
                    chunk.len(),
                    first_failure.code()
                );
            }
        }

        Ok(())
    }

    /// Sends a notification message to the Gmail retry inbox sync queue
    #[tracing::instrument(skip(self))]
    pub async fn enqueue_gmail_retry_inbox_sync_notification(
        &self,
        message: InboxSyncPubsubMessage,
    ) -> anyhow::Result<()> {
        if let Some(gmail_inbox_sync_retry_queue) = &self.gmail_inbox_sync_retry_queue {
            return enqueue_notification(&self.inner, gmail_inbox_sync_retry_queue, &message, None)
                .await;
        }
        anyhow::bail!("gmail_inbox_sync_retry_queue is not configured")
    }

    /// Sends a message to the Gmail operations queue
    #[tracing::instrument(skip(self, message), fields(link_id = %message.link_id), err)]
    pub async fn enqueue_gmail_ops_notification(
        &self,
        message: GmailOpsPubsubMessage,
    ) -> anyhow::Result<()> {
        if let Some(gmail_ops_queue) = &self.gmail_ops_queue {
            return enqueue_notification(&self.inner, gmail_ops_queue, &message, None).await;
        }
        anyhow::bail!("gmail_ops_queue is not configured")
    }

    /// Sends a batch of messages to the Gmail operations queue.
    /// Messages are batched into groups of up to 10 (SQS limit).
    #[tracing::instrument(skip(self, messages), fields(message_count = messages.len()), err)]
    pub async fn enqueue_gmail_ops_notifications_batch(
        &self,
        messages: Vec<GmailOpsPubsubMessage>,
    ) -> anyhow::Result<()> {
        let Some(gmail_ops_queue) = &self.gmail_ops_queue else {
            anyhow::bail!("gmail_ops_queue is not configured")
        };

        if messages.is_empty() {
            return Ok(());
        }

        let entries: Vec<SendMessageBatchRequestEntry> = messages
            .iter()
            .enumerate()
            .map(|(i, msg)| {
                let body = serde_json::to_string(msg)?;
                SendMessageBatchRequestEntry::builder()
                    .id(i.to_string())
                    .message_body(body)
                    .build()
                    .context("Failed to build batch entry")
            })
            .collect::<anyhow::Result<Vec<_>>>()?;

        for chunk in entries.chunks(MAX_BATCH_SIZE) {
            let result = self
                .inner
                .send_message_batch()
                .queue_url(gmail_ops_queue)
                .set_entries(Some(chunk.to_vec()))
                .send()
                .await
                .context("Failed to send gmail ops batch")?;

            let failed = result.failed();
            if !failed.is_empty() {
                tracing::error!(
                    failed_count = failed.len(),
                    "Partial failure in gmail ops batch send"
                );
                anyhow::bail!(
                    "Partial batch failure: {} messages failed to send",
                    failed.len()
                );
            }
        }

        Ok(())
    }

    /// Sends a message to the Gmail operations retry queue, delivered after
    /// `delay_seconds`.
    #[tracing::instrument(skip(self, message), fields(link_id = %message.link_id), err)]
    pub async fn enqueue_gmail_ops_retry_notification(
        &self,
        message: GmailOpsPubsubMessage,
        delay_seconds: i32,
    ) -> anyhow::Result<()> {
        if let Some(gmail_ops_retry_queue) = &self.gmail_ops_retry_queue {
            return enqueue_notification(
                &self.inner,
                gmail_ops_retry_queue,
                &message,
                Some(delay_seconds).filter(|delay| *delay > 0),
            )
            .await;
        }
        anyhow::bail!("gmail_ops_retry_queue is not configured")
    }
}

#[tracing::instrument(skip(sqs_client, message))]
async fn enqueue_notification<T: serde::Serialize + std::fmt::Debug>(
    sqs_client: &aws_sdk_sqs::Client,
    queue_url: &str,
    message: &T,
    delay_seconds: Option<i32>,
) -> anyhow::Result<()> {
    let message_str = serde_json::to_string(message)?;

    let mut request = sqs_client
        .send_message()
        .queue_url(queue_url)
        .message_body(message_str)
        .set_delay_seconds(delay_seconds);
    if let Some(context) = crate::email::trace_context::attribute() {
        request = request.message_attributes(crate::email::trace_context::ATTRIBUTE, context);
    }
    request.send().await?;
    Ok(())
}

#[cfg(test)]
mod test {
    use super::*;
    use aws_sdk_sqs::config::{BehaviorVersion, Credentials, Region, retry::RetryConfig};
    use email_types::gmail::inbox_sync::{DeleteMessagePayload, InboxSyncOperation};
    use uuid::Uuid;
    use wiremock::matchers::{header, method};

    fn message(link_id: Uuid, index: usize) -> InboxSyncPubsubMessage {
        InboxSyncPubsubMessage {
            link_id,
            operation: InboxSyncOperation::DeleteMessage(DeleteMessagePayload {
                provider_message_id: format!("msg-{index}"),
            }),
        }
    }

    fn client_for(endpoint: &str) -> SQS {
        let config = aws_sdk_sqs::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new("us-east-1"))
            .credentials_provider(Credentials::new("test", "test", None, None, "test"))
            .endpoint_url(endpoint)
            .retry_config(RetryConfig::disabled())
            .build();
        SQS::new(aws_sdk_sqs::Client::from_conf(config))
            .gmail_inbox_sync_queue(&format!("{endpoint}/gmail-inbox-sync"))
    }

    #[tokio::test]
    async fn gmail_inbox_sync_batch_chunks_by_sqs_limit_and_preserves_messages() {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(method("POST"))
            .and(header("x-amz-target", "AmazonSQS.SendMessageBatch"))
            .respond_with(
                wiremock::ResponseTemplate::new(200)
                    .insert_header("content-type", "application/x-amz-json-1.0")
                    .set_body_string(r#"{"Successful":[],"Failed":[]}"#),
            )
            .mount(&server)
            .await;

        let sqs = client_for(&server.uri());
        let link_id = Uuid::from_u128(0x99);
        let messages: Vec<_> = (0..25).map(|i| message(link_id, i)).collect();

        sqs.enqueue_gmail_inbox_sync_notifications_batch(&messages)
            .await
            .unwrap();

        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 3);
        let mut batch_sizes = Vec::new();
        let mut sent_ids = Vec::new();
        for request in &requests {
            let body: serde_json::Value = serde_json::from_slice(&request.body).unwrap();
            let entries = body["Entries"].as_array().unwrap();
            batch_sizes.push(entries.len());
            for entry in entries {
                let decoded: InboxSyncPubsubMessage =
                    serde_json::from_str(entry["MessageBody"].as_str().unwrap()).unwrap();
                assert_eq!(decoded.link_id, link_id);
                match decoded.operation {
                    InboxSyncOperation::DeleteMessage(DeleteMessagePayload {
                        provider_message_id,
                    }) => sent_ids.push(provider_message_id),
                    other => panic!("unexpected operation {other}"),
                }
            }
        }
        assert_eq!(batch_sizes, [10, 10, 5]);
        assert_eq!(
            sent_ids,
            (0..25).map(|i| format!("msg-{i}")).collect::<Vec<_>>()
        );
    }

    #[tokio::test]
    async fn gmail_inbox_sync_batch_sends_nothing_when_empty_and_errors_on_partial_failure() {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(method("POST"))
            .and(header("x-amz-target", "AmazonSQS.SendMessageBatch"))
            .respond_with(
                wiremock::ResponseTemplate::new(200)
                    .insert_header("content-type", "application/x-amz-json-1.0")
                    .set_body_string(
                        r#"{"Successful":[],"Failed":[{"Id":"0","SenderFault":false,"Code":"InternalError"}]}"#,
                    ),
            )
            .mount(&server)
            .await;

        let sqs = client_for(&server.uri());
        sqs.enqueue_gmail_inbox_sync_notifications_batch(&[])
            .await
            .unwrap();
        assert!(server.received_requests().await.unwrap().is_empty());

        let err = sqs
            .enqueue_gmail_inbox_sync_notifications_batch(&[message(Uuid::from_u128(1), 0)])
            .await
            .unwrap_err();
        assert!(
            err.to_string().contains("InternalError"),
            "unexpected error: {err}"
        );
    }

    #[tokio::test]
    async fn gmail_inbox_sync_batch_fails_when_queue_is_not_configured() {
        let config = aws_sdk_sqs::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new("us-east-1"))
            .build();
        let sqs = SQS::new(aws_sdk_sqs::Client::from_conf(config));
        let err = sqs
            .enqueue_gmail_inbox_sync_notifications_batch(&[])
            .await
            .unwrap_err();
        assert!(
            err.to_string()
                .contains("gmail_inbox_sync_queue is not configured")
        );
    }
}
