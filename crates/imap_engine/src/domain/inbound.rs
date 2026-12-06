//! Inbound ports: the typed use cases a host process calls in process.
//!
//! Every account-scoped call names the exact [`Binding`] the host authorized,
//! and the [`OperationClass`] whose admission capacity it may use. The traits
//! use `async_trait` because hosts hold them as `Arc<dyn ...>`.
use super::{
    account_settings::{AccountMailSettings, UpdateFolderSettings},
    models::*,
};
use macro_user_id::{cowlike::ArcCowStr, email::Email};
use std::sync::Arc;
use uuid::Uuid;

/// Enrollment, credentials and per-account settings.
#[async_trait::async_trait]
pub trait ImapAccounts: Send + Sync {
    /// Password-free server settings for an address, admitted per owner.
    async fn discover(&self, owner: &str, email: &Email<ArcCowStr<'_>>)
    -> Result<Discovery, Error>;
    /// Probe and encrypt credentials, bound to their owner and a short expiry.
    async fn verify(&self, input: VerifyRequest) -> Result<Verification, Error>;
    /// Promote the owner's verification into this link's credentials.
    async fn connect(&self, link: Uuid, input: ConnectRequest) -> Result<Binding, Error>;
    /// Remove this exact credential generation and its mailbox state.
    async fn disconnect(&self, binding: Binding) -> Result<(), Error>;
    /// Sanitized endpoints and folder routing.
    async fn mail_settings(&self, binding: Binding) -> Result<AccountMailSettings, Error>;
    /// Conditionally change folder routing.
    async fn update_mail_settings(
        &self,
        binding: Binding,
        input: UpdateFolderSettings,
    ) -> Result<AccountMailSettings, Error>;
}

/// Mailbox reads and on-demand synchronization.
#[async_trait::async_trait]
pub trait ImapMailbox: Send + Sync {
    /// Refreshed folder catalog.
    async fn folders(&self, binding: Binding, class: OperationClass) -> Result<Vec<Folder>, Error>;
    /// One durable journal page after `position`.
    async fn changes(
        &self,
        binding: Binding,
        class: OperationClass,
        folder: &FolderId,
        position: Option<&JournalPosition>,
    ) -> Result<ChangePage, Error>;
    /// Current message with its source, or `None` once it is gone.
    async fn message(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
    ) -> Result<Option<Message>, Error>;
    /// Raw MIME of a current message.
    async fn mime(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
    ) -> Result<Vec<u8>, Error>;
    /// The indexed organization snapshot, without downloading a body.
    async fn organization(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
    ) -> Result<Option<Message>, Error>;
    /// Organization read live from the provider, for a conditional write.
    async fn live_organization(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
    ) -> Result<Option<Message>, Error>;
    /// Newest incoming messages, at most 100.
    async fn recent_inbox(
        &self,
        binding: Binding,
        class: OperationClass,
        limit: u32,
    ) -> Result<Vec<Message>, Error>;
    /// One decoded MIME part.
    async fn attachment(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
        part: &PartPath,
    ) -> Result<Vec<u8>, Error>;
    /// Run one synchronization pass now; `true` when it finished its scope.
    async fn sync_now(&self, binding: Binding, scope: SyncScope) -> Result<bool, Error>;
}

/// Conditional organization writes.
#[async_trait::async_trait]
pub trait ImapCommands: Send + Sync {
    /// Apply a desired action against the observed organization version.
    async fn apply(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
        request: ActionRequest,
    ) -> Result<WriteReceipt, Error>;
}

/// Drafts, their attachments and exactly-once submission.
#[async_trait::async_trait]
pub trait ImapDrafts: Send + Sync {
    /// Draft metadata, settling an Unknown submission first when it can.
    async fn draft(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
    ) -> Result<Option<Draft>, Error>;
    /// Drafts created for one app correlation id.
    async fn find_drafts(
        &self,
        binding: Binding,
        class: OperationClass,
        correlation: Uuid,
    ) -> Result<Vec<Draft>, Error>;
    /// Idempotent creation keyed by the correlation id.
    async fn create_draft(
        &self,
        binding: Binding,
        class: OperationClass,
        input: DraftInput,
    ) -> Result<Draft, Error>;
    /// Conditional edit against the observed version.
    async fn update_draft(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
        version: &str,
        input: DraftInput,
    ) -> Result<Draft, Error>;
    /// Conditional deletion against the observed version.
    async fn delete_draft(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
        version: &str,
    ) -> Result<(), Error>;
    /// Attachment metadata.
    async fn attachments(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
    ) -> Result<Vec<DraftAttachment>, Error>;
    /// Idempotent attachment add.
    async fn add_attachment(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
        input: AttachmentInput,
    ) -> Result<DraftAttachment, Error>;
    /// Idempotent attachment removal.
    async fn delete_attachment(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
        attachment: &str,
    ) -> Result<(), Error>;
    /// Start a resumable upload for one attachment.
    async fn create_upload(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
        input: AttachmentInput,
    ) -> Result<UploadSession, Error>;
    /// Upload progress.
    async fn inspect_upload(
        &self,
        binding: Binding,
        class: OperationClass,
        id: Uuid,
    ) -> Result<UploadSession, Error>;
    /// Append the next byte range, or accept a retried one unchanged.
    async fn upload_range(
        &self,
        binding: Binding,
        class: OperationClass,
        id: Uuid,
        offset: u64,
        total: u64,
        bytes: Vec<u8>,
    ) -> Result<UploadSession, Error>;
    /// Submit once. The admitted attempt runs on the engine's own task
    /// tracker, so dropping this future never abandons it; a replay returns
    /// the stored outcome.
    async fn submit(
        self: Arc<Self>,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
    ) -> Result<SubmissionOutcome, Error>;
}

/// The background half of the engine: per-account actors, IDLE and polling.
#[async_trait::async_trait]
pub trait ImapRuntime: Send + Sync {
    /// Schedule account actors until the shutdown token the engine was built
    /// with is cancelled, spawning them on its task tracker.
    async fn run(self: Arc<Self>);
    /// Wake a running account after a host-side change.
    fn wake(&self, link: Uuid);
}

/// Password-free provider classification of an address, before any account
/// exists. Held as `Arc<dyn ...>`, so it uses `async_trait`.
#[async_trait::async_trait]
pub trait ImapProviderHints: Send + Sync {
    /// Discovery from the domain alone: catalog entries and domain-only DNS.
    async fn lookup(&self, email: &Email<ArcCowStr<'_>>) -> Result<Discovery, Error>;
}

/// Every account-facing port of one engine, for hosts that hold one handle.
pub trait ImapEngine: ImapAccounts + ImapMailbox + ImapCommands + ImapDrafts {}
impl<Engine> ImapEngine for Engine where
    Engine: ImapAccounts + ImapMailbox + ImapCommands + ImapDrafts + ?Sized
{
}
