//! The engine's inbound ports, each a typed view over one operation.
use super::*;
use crate::domain::{
    account_settings::{AccountMailSettings, UpdateFolderSettings},
    inbound::{ImapAccounts, ImapCommands, ImapDrafts, ImapMailbox, ImapRuntime},
};

#[async_trait::async_trait]
impl ImapAccounts for Engine {
    async fn discover(&self, email: &Email<ArcCowStr<'_>>) -> Result<Discovery, Error> {
        self.discover_remote(email).await
    }
    async fn verify(&self, input: VerifyRequest) -> Result<Verification, Error> {
        Engine::verify(self, input).await
    }
    async fn connect(&self, link: Uuid, input: ConnectRequest) -> Result<Binding, Error> {
        Engine::connect(self, link, input).await
    }
    async fn disconnect(&self, binding: Binding) -> Result<(), Error> {
        self.delete(binding).await
    }
    async fn mail_settings(&self, binding: Binding) -> Result<AccountMailSettings, Error> {
        self.account_mail_settings(binding).await
    }
    async fn update_mail_settings(
        &self,
        binding: Binding,
        input: UpdateFolderSettings,
    ) -> Result<AccountMailSettings, Error> {
        Engine::update_mail_settings(self, binding, input).await
    }
}

#[async_trait::async_trait]
impl ImapMailbox for Engine {
    async fn folders(&self, binding: Binding, class: OperationClass) -> Result<Vec<Folder>, Error> {
        match self.perform(binding, Operation::Folders, class).await? {
            Reply::Folders(folders) => Ok(folders),
            other => Err(other.unexpected()),
        }
    }
    async fn changes(
        &self,
        binding: Binding,
        class: OperationClass,
        folder: &FolderId,
        position: Option<&JournalPosition>,
    ) -> Result<ChangePage, Error> {
        let operation = Operation::Changes {
            folder: folder.to_owned(),
            position: position.cloned(),
        };
        match self.perform(binding, operation, class).await? {
            Reply::Changes(page) => Ok(page),
            other => Err(other.unexpected()),
        }
    }
    async fn message(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &str,
    ) -> Result<Option<Message>, Error> {
        let operation = Operation::Message { id: id.to_owned() };
        match self.perform(binding, operation, class).await? {
            Reply::Message(message) => Ok(message),
            other => Err(other.unexpected()),
        }
    }
    async fn mime(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &str,
    ) -> Result<Vec<u8>, Error> {
        let message = ImapMailbox::message(self, binding, class, id)
            .await?
            .ok_or(Error::NotFound)?;
        STANDARD
            .decode(message.mime_base64)
            .map_err(|_| Error::ConnectionUnavailable)
    }
    async fn organization(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &str,
    ) -> Result<Option<Message>, Error> {
        let operation = Operation::Organization { id: id.to_owned() };
        match self.perform(binding, operation, class).await? {
            Reply::Message(message) => Ok(message),
            other => Err(other.unexpected()),
        }
    }
    async fn live_organization(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &str,
    ) -> Result<Option<Message>, Error> {
        let operation = Operation::LiveOrganization { id: id.to_owned() };
        match self.perform(binding, operation, class).await? {
            Reply::Message(message) => Ok(message),
            other => Err(other.unexpected()),
        }
    }
    async fn recent_inbox(
        &self,
        binding: Binding,
        class: OperationClass,
        limit: u32,
    ) -> Result<Vec<Message>, Error> {
        match self
            .perform(binding, Operation::RecentInbox { limit }, class)
            .await?
        {
            Reply::Messages(messages) => Ok(messages),
            other => Err(other.unexpected()),
        }
    }
    async fn attachment(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &str,
        part: &PartPath,
    ) -> Result<Vec<u8>, Error> {
        let operation = Operation::Attachment {
            id: id.to_owned(),
            part: part.clone(),
        };
        match self.perform(binding, operation, class).await? {
            Reply::Bytes(bytes) => Ok(bytes),
            other => Err(other.unexpected()),
        }
    }
    async fn sync_now(&self, binding: Binding, scope: SyncScope) -> Result<bool, Error> {
        match self
            .perform(
                binding,
                Operation::Sync { scope },
                OperationClass::Interactive,
            )
            .await?
        {
            Reply::Synced(outcome) => Ok(outcome == folder_sync::PassOutcome::Complete),
            other => Err(other.unexpected()),
        }
    }
}

#[async_trait::async_trait]
impl ImapCommands for Engine {
    async fn apply(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &str,
        request: ActionRequest,
    ) -> Result<WriteReceipt, Error> {
        let operation = Operation::Apply {
            id: id.to_owned(),
            request,
        };
        match self.perform(binding, operation, class).await? {
            Reply::Receipt(receipt) => Ok(receipt),
            other => Err(other.unexpected()),
        }
    }
}

#[async_trait::async_trait]
impl ImapDrafts for Engine {
    async fn draft(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &str,
    ) -> Result<Option<Draft>, Error> {
        let operation = Operation::GetDraft { id: id.to_owned() };
        match self.perform(binding, operation, class).await? {
            Reply::MaybeDraft(draft) => Ok(draft),
            other => Err(other.unexpected()),
        }
    }
    async fn find_drafts(
        &self,
        binding: Binding,
        class: OperationClass,
        correlation: Uuid,
    ) -> Result<Vec<Draft>, Error> {
        match self
            .perform(binding, Operation::FindDrafts { correlation }, class)
            .await?
        {
            Reply::Drafts(drafts) => Ok(drafts),
            other => Err(other.unexpected()),
        }
    }
    async fn create_draft(
        &self,
        binding: Binding,
        class: OperationClass,
        input: DraftInput,
    ) -> Result<Draft, Error> {
        match self
            .perform(binding, Operation::CreateDraft { input }, class)
            .await?
        {
            Reply::Draft(draft) => Ok(draft),
            other => Err(other.unexpected()),
        }
    }
    async fn update_draft(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &str,
        version: &str,
        input: DraftInput,
    ) -> Result<Draft, Error> {
        let operation = Operation::UpdateDraft {
            id: id.to_owned(),
            version: version.to_owned(),
            input,
        };
        match self.perform(binding, operation, class).await? {
            Reply::Draft(draft) => Ok(draft),
            other => Err(other.unexpected()),
        }
    }
    async fn delete_draft(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &str,
        version: &str,
    ) -> Result<(), Error> {
        let operation = Operation::DeleteDraft {
            id: id.to_owned(),
            version: version.to_owned(),
        };
        match self.perform(binding, operation, class).await? {
            Reply::Done => Ok(()),
            other => Err(other.unexpected()),
        }
    }
    async fn attachments(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &str,
    ) -> Result<Vec<DraftAttachment>, Error> {
        let operation = Operation::Attachments { id: id.to_owned() };
        match self.perform(binding, operation, class).await? {
            Reply::Attachments(attachments) => Ok(attachments),
            other => Err(other.unexpected()),
        }
    }
    async fn add_attachment(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &str,
        input: AttachmentInput,
    ) -> Result<DraftAttachment, Error> {
        let operation = Operation::AddAttachment {
            id: id.to_owned(),
            input,
        };
        match self.perform(binding, operation, class).await? {
            Reply::Attachment(attachment) => Ok(attachment),
            other => Err(other.unexpected()),
        }
    }
    async fn delete_attachment(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &str,
        attachment: &str,
    ) -> Result<(), Error> {
        let operation = Operation::DeleteAttachment {
            id: id.to_owned(),
            attachment: attachment.to_owned(),
        };
        match self.perform(binding, operation, class).await? {
            Reply::Done => Ok(()),
            other => Err(other.unexpected()),
        }
    }
    async fn create_upload(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &str,
        input: AttachmentInput,
    ) -> Result<UploadSession, Error> {
        let operation = Operation::CreateUpload {
            id: id.to_owned(),
            input,
        };
        match self.perform(binding, operation, class).await? {
            Reply::Upload(session) => Ok(session),
            other => Err(other.unexpected()),
        }
    }
    async fn inspect_upload(
        &self,
        binding: Binding,
        class: OperationClass,
        id: Uuid,
    ) -> Result<UploadSession, Error> {
        match self
            .perform(binding, Operation::InspectUpload { id }, class)
            .await?
        {
            Reply::Upload(session) => Ok(session),
            other => Err(other.unexpected()),
        }
    }
    async fn upload_range(
        &self,
        binding: Binding,
        class: OperationClass,
        id: Uuid,
        offset: u64,
        total: u64,
        bytes: Vec<u8>,
    ) -> Result<UploadSession, Error> {
        let operation = Operation::UploadRange {
            id,
            offset,
            total,
            bytes,
        };
        match self.perform(binding, operation, class).await? {
            Reply::Upload(session) => Ok(session),
            other => Err(other.unexpected()),
        }
    }
    async fn submit(
        self: Arc<Self>,
        binding: Binding,
        class: OperationClass,
        id: &str,
    ) -> Result<SubmissionOutcome, Error> {
        match self.submit_tracked(binding, class, id.to_owned()).await? {
            Reply::Submission(outcome) => Ok(outcome),
            other => Err(other.unexpected()),
        }
    }
}

#[async_trait::async_trait]
impl ImapRuntime for Engine {
    async fn run(self: Arc<Self>) {
        self.run_scheduler().await;
    }
    fn wake(&self, link: Uuid) {
        self.wake_account(link);
    }
}
