//! Adapt the durable draft coordinator to local engine drafts and SMTP admission.

use super::*;
use email::domain::mailbox::drafts::ports::DraftGateway;
use uuid::Uuid;

fn draft(source: models::Draft) -> Result<ProviderDraft, EmailApiError> {
    Ok(ProviderDraft {
        id: ProviderId::new(source.id)?,
        conversation_id: ProviderId::new(source.conversation_id)?,
        version: Some(source.version),
        is_draft: source.is_draft,
        app_revision: Some(source.app_revision),
        content_fingerprint: Some(source.content_fingerprint),
        // The engine digests a draft's content as a whole, not per field.
        field_digests: Default::default(),
    })
}
fn input(request: &DraftRequest) -> Result<models::DraftInput, EmailApiError> {
    Ok(models::DraftInput {
        correlation: request.correlation,
        revision: request.revision,
        reply_to: request
            .reply_to
            .as_ref()
            .map(|id| message_id(id.as_str()))
            .transpose()?,
        content: serde_json::to_value(&request.content).map_err(|_| EmailApiError::Permanent {
            message: "invalid IMAP draft content".into(),
        })?,
    })
}
fn attachment(source: models::DraftAttachment) -> Result<DraftAttachment, EmailApiError> {
    Ok(DraftAttachment {
        id: ProviderId::new(source.id)?,
        name: source.name,
        size: source.size,
        content_id: source.content_id,
        inline: source.inline,
    })
}
fn attachment_input(content: AttachmentContent<'_>) -> models::AttachmentInput {
    models::AttachmentInput {
        name: content.name.into(),
        content_type: content.content_type.into(),
        content_id: content.content_id.into(),
        inline: content.inline,
        data_base64: STANDARD.encode(content.data),
    }
}
fn upload(mailbox: MailboxKey, session: models::UploadSession) -> AttachmentUploadSession {
    // A local capability encodes both the owning link and engine upload id.
    // The adapter parses it; it is never fetched as a user-supplied HTTP URL.
    AttachmentUploadSession {
        url: UploadUrl::new(format!("imap-upload:{}/{}", mailbox.link_id, session.id)),
        expires_at: session.expires_at,
        next_offset: session.next_offset,
    }
}
fn upload_id(mailbox: MailboxKey, url: &UploadUrl) -> Result<Uuid, EmailApiError> {
    let value = url
        .expose()
        .strip_prefix("imap-upload:")
        .ok_or(EmailApiError::Forbidden)?;
    let (link, id) = value.split_once('/').ok_or(EmailApiError::Forbidden)?;
    if Uuid::parse_str(link).ok() != Some(mailbox.link_id) {
        return Err(EmailApiError::Forbidden);
    }
    Uuid::parse_str(id).map_err(|_| EmailApiError::Forbidden)
}
impl DraftGateway for ImapMailboxGateway {
    async fn get_draft(
        &self,
        mailbox: MailboxKey,
        id: &ProviderId,
    ) -> Result<Option<ProviderDraft>, EmailApiError> {
        let Ok(id) = message_id(id.as_str()) else {
            return Ok(None);
        };
        let result = self.engine.draft(binding(mailbox), self.class, &id).await;
        self.record(mailbox, result).await?.map(draft).transpose()
    }
    async fn find_drafts(
        &self,
        mailbox: MailboxKey,
        id: Uuid,
    ) -> Result<Vec<ProviderDraft>, EmailApiError> {
        let result = self
            .engine
            .find_drafts(binding(mailbox), self.class, id)
            .await;
        self.record(mailbox, result)
            .await?
            .into_iter()
            .map(draft)
            .collect()
    }
    async fn create_draft(
        &self,
        mailbox: MailboxKey,
        request: &DraftRequest,
    ) -> Result<ProviderDraft, EmailApiError> {
        let result = self
            .engine
            .create_draft(binding(mailbox), self.class, input(request)?)
            .await;
        draft(self.record(mailbox, result).await?)
    }
    async fn update_draft(
        &self,
        mailbox: MailboxKey,
        id: &ProviderId,
        request: &DraftRequest,
        version: &str,
    ) -> Result<ProviderDraft, EmailApiError> {
        let result = self
            .engine
            .update_draft(
                binding(mailbox),
                self.class,
                &message_id(id.as_str())?,
                version,
                input(request)?,
            )
            .await;
        draft(self.record(mailbox, result).await?)
    }
    async fn delete_draft(
        &self,
        mailbox: MailboxKey,
        id: &ProviderId,
        version: &str,
    ) -> Result<(), EmailApiError> {
        let result = self
            .engine
            .delete_draft(
                binding(mailbox),
                self.class,
                &message_id(id.as_str())?,
                version,
            )
            .await;
        self.record(mailbox, result).await
    }
    async fn attachments(
        &self,
        mailbox: MailboxKey,
        id: &ProviderId,
    ) -> Result<Vec<DraftAttachment>, EmailApiError> {
        let result = self
            .engine
            .attachments(binding(mailbox), self.class, &message_id(id.as_str())?)
            .await;
        self.record(mailbox, result)
            .await?
            .into_iter()
            .map(attachment)
            .collect()
    }
    async fn add_attachment(
        &self,
        mailbox: MailboxKey,
        id: &ProviderId,
        content: AttachmentContent<'_>,
    ) -> Result<DraftAttachment, EmailApiError> {
        let result = self
            .engine
            .add_attachment(
                binding(mailbox),
                self.class,
                &message_id(id.as_str())?,
                attachment_input(content),
            )
            .await;
        attachment(self.record(mailbox, result).await?)
    }
    async fn delete_attachment(
        &self,
        mailbox: MailboxKey,
        id: &ProviderId,
        attachment: &ProviderId,
    ) -> Result<(), EmailApiError> {
        let result = self
            .engine
            .delete_attachment(
                binding(mailbox),
                self.class,
                &message_id(id.as_str())?,
                attachment.as_str(),
            )
            .await;
        self.record(mailbox, result).await
    }
    async fn create_upload(
        &self,
        mailbox: MailboxKey,
        id: &ProviderId,
        content: AttachmentContent<'_>,
    ) -> Result<AttachmentUploadSession, EmailApiError> {
        let content = attachment_input(AttachmentContent {
            data: &[],
            ..content
        });
        let result = self
            .engine
            .create_upload(
                binding(mailbox),
                self.class,
                &message_id(id.as_str())?,
                content,
            )
            .await;
        Ok(upload(mailbox, self.record(mailbox, result).await?))
    }
    async fn inspect_upload(
        &self,
        mailbox: MailboxKey,
        url: &UploadUrl,
    ) -> Result<AttachmentUploadSession, EmailApiError> {
        let result = self
            .engine
            .inspect_upload(binding(mailbox), self.class, upload_id(mailbox, url)?)
            .await;
        Ok(upload(mailbox, self.record(mailbox, result).await?))
    }
    async fn upload_range(
        &self,
        mailbox: MailboxKey,
        url: &UploadUrl,
        offset: u64,
        total: u64,
        bytes: &[u8],
    ) -> Result<UploadProgress, EmailApiError> {
        let result = self
            .engine
            .upload_range(
                binding(mailbox),
                self.class,
                upload_id(mailbox, url)?,
                offset,
                total,
                bytes.to_vec(),
            )
            .await;
        let session = self.record(mailbox, result).await?;
        Ok(if session.attachment.is_some() {
            UploadProgress::Complete
        } else {
            UploadProgress::Continue(upload(mailbox, session))
        })
    }
    /// The engine returns a draft's committed outcome without sending again,
    /// and commits Unknown only immediately before the SMTP terminator. A draft
    /// with no outcome was never terminated, so Submit may be replayed.
    fn submission_replayable(&self) -> bool {
        true
    }
    async fn submit_draft(
        &self,
        mailbox: MailboxKey,
        id: &ProviderId,
    ) -> Result<SubmissionOutcome, EmailApiError> {
        // An id the engine could not have issued names no draft, as below.
        let Ok(id) = message_id(id.as_str()) else {
            return Ok(SubmissionOutcome::Unknown);
        };
        let result = self
            .engine
            .clone()
            .submit(binding(mailbox), self.class, &id)
            .await;
        match result {
            // The engine lost its command lease or binding before committing
            // an outcome, or is stopping. Either way it sent no terminator;
            // the coordinator replays the submission.
            Err(models::Error::Conflict | models::Error::ShuttingDown) => {
                return Err(EmailApiError::Transient {
                    message: "IMAP submission was interrupted before SMTP could accept it".into(),
                });
            }
            // Without the draft or a readable request, the outcome cannot be
            // established; confirm it from Sent evidence instead.
            Err(models::Error::NotFound | models::Error::Invalid) => {
                return Ok(SubmissionOutcome::Unknown);
            }
            _ => {}
        }
        Ok(match self.record(mailbox, result).await? {
            models::SubmissionOutcome::Accepted => SubmissionOutcome::Accepted,
            models::SubmissionOutcome::Unknown => SubmissionOutcome::Unknown,
            models::SubmissionOutcome::Rejected { refusal } => {
                return Err(EmailApiError::SendRejected {
                    reason: SendRejectionReason::ProviderRejected,
                    refusal: Some(refusal),
                    message: "SMTP server refused submission before the message body".into(),
                });
            }
        })
    }
}

#[cfg(test)]
mod test;
