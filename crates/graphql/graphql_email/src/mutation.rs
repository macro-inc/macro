use email_thread_id::EmailThreadId;
use std::{future::Future, marker::PhantomData, pin::Pin, sync::Arc};

use async_graphql::{Context, ErrorExtensions, ID, InputObject, Object, OutputType};
use chrono::Utc;
use {
    email_core::models::ContactInfo, email_core::models::CreateDraftInput,
    email_core::models::CreatedDraft, email_core::models::DeletedUserDraft,
    email_core::models::EmailErr, email_core::models::Message, email_core::models::SavedUserDraft,
    email_core::models::SetThreadsArchivedResult, email_core::models::UpdateThreadLabelsResult,
    email_core::ports::EmailService,
};

use crate::loaders::EmailContentMessage;
use crate::objects::GraphqlSoupEmailMessage;
use graphql_common::{parse_id, require_authenticated_user};
use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument;
use uuid::Uuid;

mod folders;
mod send;
use folders::{EmailThreadFolderOutcome, SetEmailThreadFolderStatesInput};
use send::{SendEmailMessageInput, SendEmailMessagePayload};

#[cfg(test)]
mod test;

/// Domain-facing capability required by email thread mutations.
#[derive(async_graphql::Enum, Clone, Copy, PartialEq, Eq)]
pub enum EmailMessageResolutionAction {
    /// Apply local edits over the reviewed provider version.
    KeepLocal,
    /// Replace the local editor content with the provider's current draft.
    UseProvider,
    /// Reconcile the recorded uncertain operation again.
    Recheck,
    /// Deliberately retry delivery after acknowledging possible duplication.
    RetrySend,
}

/// Resolve exactly the message revision and provider version the user reviewed.
#[derive(InputObject)]
pub struct ResolveEmailMessageOperationInput {
    /// Stable Macro message ID.
    pub message_id: ID,
    /// Opaque revision returned by operationStatus.
    pub revision: String,
    /// Opaque provider version returned by operationStatus.
    pub remote_version: Option<String>,
    /// Explicit recovery action.
    pub action: EmailMessageResolutionAction,
    /// Required only for RetrySend; never inferred from a timeout.
    #[graphql(default)]
    pub accept_duplicate_risk: bool,
}

/// Domain-facing capability required by email thread mutations.
pub trait EmailMutationService: Send + Sync + 'static {
    /// Resolve an owned/delegated message's conflict or uncertain delivery.
    fn resolve_email_message_operation(
        &self,
        user_id: MacroUserIdStr<'static>,
        request: email_core::models::mailbox_operation::MessageResolutionRequest,
    ) -> impl Future<Output = Result<Uuid, EmailErr>> + Send;
    /// Apply provider-neutral state to an inbox owned by or delegated to the actor.
    fn set_email_thread_state(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
        action: email_core::models::mailbox_action::MailboxAction,
    ) -> impl Future<Output = Result<(), EmailErr>> + Send;
    /// Send from a caller-accessible inbox, with server-side sender validation.
    fn send_email_message(
        &self,
        user_id: MacroUserIdStr<'static>,
        link_id: Option<Uuid>,
        input: CreateDraftInput,
    ) -> impl Future<Output = Result<CreatedDraft, EmailErr>> + Send;

    /// Mark an accessible email thread as seen by the authenticated user.
    fn mark_email_thread_seen(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> impl Future<Output = Result<(), EmailErr>> + Send;

    /// Mark an accessible email thread unread, resolving its inbox's label server-side.
    fn mark_email_thread_unread(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> impl Future<Output = Result<(), EmailErr>> + Send;

    /// Archive or unarchive an owned/delegated thread through its owning inbox.
    fn set_email_thread_archived(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
        archived: bool,
    ) -> impl Future<Output = Result<(), EmailErr>> + Send;

    /// Archive or unarchive owned/delegated threads with one provider write per inbox.
    fn set_email_threads_archived(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_ids: Vec<Uuid>,
        archived: bool,
    ) -> impl Future<Output = Result<SetThreadsArchivedResult, EmailErr>> + Send;

    /// Add or remove one label from every message in an accessible email thread.
    fn update_email_thread_label(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
        label_id: Uuid,
        value: bool,
    ) -> impl Future<Output = Result<UpdateThreadLabelsResult, EmailErr>> + Send;

    /// Create or update a draft for the authenticated user, resolving the
    /// sending inbox from `link_id` (or the caller's primary inbox).
    fn save_email_draft(
        &self,
        user_id: MacroUserIdStr<'static>,
        link_id: Option<Uuid>,
        input: CreateDraftInput,
    ) -> impl Future<Output = Result<SavedUserDraft, EmailErr>> + Send;

    /// Delete a draft for the authenticated user, idempotently: an ID that
    /// is already gone is a successful no-op.
    fn delete_email_draft(
        &self,
        user_id: MacroUserIdStr<'static>,
        draft_id: Uuid,

        expected_generation: i32,
    ) -> impl Future<Output = Result<DeletedUserDraft, EmailErr>> + Send;
}

impl<S> EmailMutationService for S
where
    S: EmailService,
{
    async fn resolve_email_message_operation(
        &self,
        user_id: MacroUserIdStr<'static>,
        request: email_core::models::mailbox_operation::MessageResolutionRequest,
    ) -> Result<Uuid, EmailErr> {
        self.resolve_message_operation(user_id, request).await
    }
    async fn set_email_thread_state(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
        action: email_core::models::mailbox_action::MailboxAction,
    ) -> Result<(), EmailErr> {
        self.change_thread_mailbox_state(user_id, EmailThreadId::from_uuid(thread_id), action)
            .await
            .map(|_| ())
    }
    async fn send_email_message(
        &self,
        user_id: MacroUserIdStr<'static>,
        link_id: Option<Uuid>,
        input: CreateDraftInput,
    ) -> Result<CreatedDraft, EmailErr> {
        self.send_message_for_user(user_id, link_id, input).await
    }

    async fn mark_email_thread_seen(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> Result<(), EmailErr> {
        self.mark_thread_seen(user_id, EmailThreadId::from_uuid(thread_id))
            .await
    }

    async fn mark_email_thread_unread(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> Result<(), EmailErr> {
        self.mark_thread_unread(user_id, EmailThreadId::from_uuid(thread_id))
            .await
    }

    async fn set_email_thread_archived(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
        archived: bool,
    ) -> Result<(), EmailErr> {
        self.set_thread_archived(user_id, EmailThreadId::from_uuid(thread_id), archived)
            .await
    }

    async fn set_email_threads_archived(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_ids: Vec<Uuid>,
        archived: bool,
    ) -> Result<SetThreadsArchivedResult, EmailErr> {
        self.set_threads_archived(user_id, thread_ids, archived)
            .await
    }

    async fn update_email_thread_label(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
        label_id: Uuid,
        value: bool,
    ) -> Result<UpdateThreadLabelsResult, EmailErr> {
        self.update_thread_labels_for_user(
            user_id,
            EmailThreadId::from_uuid(thread_id),
            label_id,
            value,
        )
        .await
    }

    async fn save_email_draft(
        &self,
        user_id: MacroUserIdStr<'static>,
        link_id: Option<Uuid>,
        input: CreateDraftInput,
    ) -> Result<SavedUserDraft, EmailErr> {
        self.save_draft_for_user(user_id, link_id, input).await
    }

    async fn delete_email_draft(
        &self,
        user_id: MacroUserIdStr<'static>,
        draft_id: Uuid,

        expected_generation: i32,
    ) -> Result<DeletedUserDraft, EmailErr> {
        self.delete_draft_for_user(user_id, draft_id, expected_generation)
            .await
    }
}

/// Boxed future that reloads an email thread after a mutation.
pub type EmailThreadMutationLoadFuture<'ctx, T> =
    Pin<Box<dyn Future<Output = async_graphql::Result<Option<T>>> + Send + 'ctx>>;

/// Supplies the canonical email-thread GraphQL object returned after a mutation.
///
/// The complete schema implements this boundary with its Soup email-thread type,
/// keeping `graphql_email` independent from the higher-level schema composition.
pub trait EmailThreadMutationOutput: Send + Sync + 'static {
    /// Canonical email-thread output object.
    type Thread: OutputType + Send + Sync + 'static;

    /// Reload the mutated thread for the authenticated viewer.
    fn load_email_thread<'ctx>(
        ctx: &'ctx Context<'_>,
        user_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> EmailThreadMutationLoadFuture<'ctx, Self::Thread>;
}

/// Root GraphQL adapter for email mutations.
pub struct GraphqlEmailMutation<S, O>(PhantomData<fn() -> (S, O)>);

impl<S, O> GraphqlEmailMutation<S, O> {
    /// Construct an email mutation root.
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<S, O> Default for GraphqlEmailMutation<S, O> {
    fn default() -> Self {
        Self::new()
    }
}

/// Input for marking an email thread as seen.
#[derive(InputObject)]
pub struct MarkEmailThreadSeenInput {
    /// Email thread to mark as seen.
    pub thread_id: ID,
}

/// Input for marking an email thread unread.
#[derive(InputObject)]
pub struct MarkEmailThreadUnreadInput {
    /// Email thread to mark unread; its inbox determines the UNREAD label.
    pub thread_id: ID,
}

/// Semantic state fields shared by every mailbox provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, async_graphql::Enum)]
pub enum EmailThreadStateField {
    /// Read/unread state.
    Read,
    /// Follow-up star/flag.
    Starred,
    /// Recoverable trash membership.
    Trashed,
    /// Junk membership.
    Junk,
}

/// Set one mailbox fact without looking up provider labels on the client.
#[derive(InputObject)]
pub struct SetEmailThreadStateInput {
    /// Accessible thread to change.
    pub thread_id: ID,
    /// Semantic mailbox fact.
    pub field: EmailThreadStateField,
    /// Desired state.
    pub value: bool,
}

/// Input for archive-based Done and its inverse. No client label lookup is needed.
#[derive(InputObject)]
pub struct SetEmailThreadArchivedInput {
    /// Thread whose inbox membership should change.
    pub thread_id: ID,
    /// True for Done; false for Mark Not Done or Undo.
    pub archived: bool,
}

/// Input for archive-based Done and its inverse on many threads at once.
#[derive(InputObject)]
pub struct SetEmailThreadsArchivedInput {
    /// Threads whose inbox membership should change, at most 100.
    pub thread_ids: Vec<ID>,
    /// True for Done; false for Mark Not Done or Undo.
    pub archived: bool,
}

/// Input for adding or removing a label from an email thread.
#[derive(InputObject)]
pub struct UpdateEmailThreadLabelInput {
    /// Email thread whose label assignment will change.
    pub thread_id: ID,
    /// Label to add or remove.
    pub label_id: ID,
    /// Whether the label should be present after the mutation.
    pub value: bool,
}

/// One recipient of an email draft.
#[derive(InputObject)]
pub struct SaveEmailDraftContactInput {
    /// Recipient email address.
    pub email: String,
    /// Recipient display name, when known.
    pub name: Option<String>,
    /// Recipient photo URL, when known.
    pub photo_url: Option<String>,
}

impl From<SaveEmailDraftContactInput> for ContactInfo {
    fn from(input: SaveEmailDraftContactInput) -> Self {
        Self {
            email: input.email,
            name: input.name,
            photo_url: input.photo_url,
        }
    }
}

/// Input for creating or updating an email draft.
///
/// The draft ID is a client-generated handle so a save queued offline stays
/// an idempotent upsert when it replays later — possibly after an app
/// restart, possibly more than once. Handles are untrusted input and never
/// become primary keys: the server resolves them through a caller-scoped
/// mapping to server-minted rows. Thread identifiers are hints: the server
/// derives authoritative thread linkage from the reply target or the
/// existing draft.
#[derive(InputObject)]
pub struct SaveEmailDraftInput {
    /// Generation from the last loaded draft. Omitted by legacy clients.
    pub draft_generation: Option<i32>,
    /// Verified sender address for the selected inbox. Absent selects its primary address.
    pub sender_email: Option<String>,
    /// Draft handle: a client-generated ID, or a server ID from a fetched
    /// draft. Resolved scoped to the caller's inboxes, and bound to the
    /// server row the save settles on, so replays converge on one draft.
    pub draft_id: ID,
    /// Sending inbox. Absent means the caller's primary inbox. Carried as a
    /// variable (not a header) so queued offline saves replay with it.
    pub link_id: Option<ID>,
    /// Message this draft replies to, when it is a reply: a server ID, or
    /// the draft handle of a message sent from this client, resolved like
    /// `draftId`.
    pub replying_to_id: Option<ID>,
    /// Provider-assigned draft ID, when the draft already exists upstream.
    pub provider_id: Option<String>,
    /// Provider-assigned thread ID hint.
    pub provider_thread_id: Option<String>,
    /// Thread handle. For replies this is a hint the server may override.
    /// For compose drafts (no reply target) it is client-generated: an
    /// unresolvable handle gets a fresh server-minted thread and is bound
    /// to it, so saves queued offline replay against one thread.
    pub thread_db_id: Option<ID>,
    /// Draft subject line.
    pub subject: String,
    /// To recipients.
    pub to: Option<Vec<SaveEmailDraftContactInput>>,
    /// Cc recipients.
    pub cc: Option<Vec<SaveEmailDraftContactInput>>,
    /// Bcc recipients.
    pub bcc: Option<Vec<SaveEmailDraftContactInput>>,
    /// Plain text body.
    pub body_text: Option<String>,
    /// HTML body, base64 URL-safe (no padding) encoded; the server decodes
    /// and sanitizes it before storing.
    pub body_html: Option<String>,
    /// Macro body.
    pub body_macro: Option<String>,
    /// Scheduled send time (RFC 3339), when the draft is scheduled.
    pub send_time: Option<String>,
}

/// Input for deleting an email draft.
#[derive(InputObject)]
pub struct DeleteEmailDraftInput {
    /// Generation from the last loaded draft.
    pub draft_generation: Option<i32>,
    /// Draft handle to delete: a client-generated ID or a server ID, resolved
    /// like a save's. A handle that is already gone (or was never bound — a
    /// discard can replay before its draft's first save ever committed)
    /// deletes nothing and still succeeds, so a delete queued offline lands
    /// cleanly however late it replays.
    pub draft_id: ID,
}

/// Result of deleting an email draft, including its surviving conversation.
pub struct DeleteEmailDraftPayload<O: EmailThreadMutationOutput> {
    draft_id: ID,
    deleted: bool,
    thread_deleted: bool,
    thread_id: Option<ID>,
    thread: Option<O::Thread>,
}

/// Result of deleting an email draft, including its surviving conversation.
#[Object(name = "DeleteEmailDraftPayload")]
impl<O: EmailThreadMutationOutput> DeleteEmailDraftPayload<O> {
    /// Requested draft identity.
    async fn draft_id(&self) -> &ID {
        &self.draft_id
    }
    /// Whether a row was removed; an absent row is an idempotent success.
    async fn deleted(&self) -> bool {
        self.deleted
    }
    /// Whether the thread was also removed.
    async fn thread_deleted(&self) -> bool {
        self.thread_deleted
    }
    /// Authorized thread identity, including a thread removed by this delete.
    async fn thread_id(&self) -> Option<&ID> {
        self.thread_id.as_ref()
    }
    /// Canonical surviving thread, when this delete found a draft.
    async fn thread(&self) -> Option<&O::Thread> {
        self.thread.as_ref()
    }
}

/// Result of archiving or unarchiving many email threads.
pub struct SetEmailThreadsArchivedPayload<O: EmailThreadMutationOutput> {
    threads: Vec<O::Thread>,
    failed_thread_ids: Vec<ID>,
}

/// Result of archiving or unarchiving many email threads.
#[Object(name = "SetEmailThreadsArchivedPayload")]
impl<O: EmailThreadMutationOutput> SetEmailThreadsArchivedPayload<O> {
    /// Primary-backed record of every requested thread the caller can still
    /// load, changed or not.
    async fn threads(&self) -> &[O::Thread] {
        &self.threads
    }
    /// Requested threads whose archive state could not change.
    async fn failed_thread_ids(&self) -> &[ID] {
        &self.failed_thread_ids
    }
}

/// Result of creating or updating an email draft.
pub struct SaveEmailDraftPayload<O: EmailThreadMutationOutput> {
    draft_id: Uuid,
    draft: GraphqlSoupEmailMessage,
    thread: O::Thread,
}

/// Result of creating or updating an email draft.
// Repeated on purpose: the schema description comes from the impl's doc,
// while `missing_docs` wants one on the struct.
#[Object(name = "SaveEmailDraftPayload")]
impl<O> SaveEmailDraftPayload<O>
where
    O: EmailThreadMutationOutput,
{
    /// Server-confirmed draft ID: the server-minted row the input's handle
    /// resolved (and is now bound) to. Use it for server-addressed calls;
    /// the handle keeps working for queued saves and deletes.
    async fn draft_id(&self) -> ID {
        ID(self.draft_id.to_string())
    }

    /// The saved draft as a full message record — selected with the thread
    /// page's message fragment so the client cache can hold the draft as a
    /// complete entity (its optimistic layer must satisfy every field the
    /// thread page reads, or the whole page read misses).
    async fn draft(&self) -> &GraphqlSoupEmailMessage {
        &self.draft
    }

    /// The draft's thread, reloaded as its authoritative cache record.
    async fn thread(&self) -> &O::Thread {
        &self.thread
    }
}

/// Builds the payload's message record from the saved draft and its persisted
/// attachments. The service fails the save response if attachment loading fails.
fn saved_draft_message(saved: SavedUserDraft) -> Message {
    let SavedUserDraft {
        operation_status,
        draft,
        link: _,
        sender,
        created_at,
        updated_at,
        labels,
        attachments,
        attachments_draft,
        attachments_forwarded,
    } = saved;
    // Derived the way the thread loader derives it; the page fragment reads
    // it, so a null here would clobber the cached value on write-through.
    let body_replyless = email_utils::body_replyless::compute_body_replyless(
        Some(&draft.subject),
        draft.body_html.as_deref(),
        draft.body_text.as_deref(),
    );
    Message {
        draft_generation: draft.draft_generation,
        operation_status,
        db_id: draft.db_id,
        provider_id: draft.provider_id,
        thread_db_id: draft.thread_db_id,
        provider_thread_id: draft.provider_thread_id,
        replying_to_id: draft.replying_to_id,
        global_id: None,
        link_id: draft.link_id,
        subject: Some(draft.subject),
        snippet: None,
        provider_history_id: None,
        internal_date_ts: None,
        sent_at: None,
        size_estimate: None,
        is_read: true,
        is_starred: false,
        is_sent: false,
        is_draft: true,
        has_attachments: !attachments.is_empty()
            || !attachments_draft.is_empty()
            || !attachments_forwarded.is_empty(),
        scheduled_send_time: draft.send_time,
        scheduled_send_status: None,
        from: Some(sender),
        to: draft.to,
        cc: draft.cc,
        bcc: draft.bcc,
        labels,
        body_text: draft.body_text,
        body_html_sanitized: draft.body_html,
        body_macro: draft.body_macro,
        body_replyless,
        calendar_invitations: Default::default(),
        attachments,
        attachments_draft,
        attachments_forwarded,
        headers_json: draft.headers_json,
        created_at,
        updated_at,
    }
}

/// Error taxonomy for the draft mutations (save and delete), mirroring the
/// REST `CreateDraftError` mapping with machine-readable `extensions.code`
/// values the client can use to offer recovery without blocking its mutation queue.
pub fn draft_mutation_error(error: &EmailErr) -> async_graphql::Error {
    if matches!(error, EmailErr::Contended) {
        return busy_error(error);
    }
    let (message, code) = match error {
        EmailErr::SendAttemptConflict => (
            "send attempt was reused with different content",
            "SEND_ATTEMPT_CONFLICT",
        ),
        EmailErr::InvalidSendSnapshot(_) => (
            "review the message and attachments before sending",
            "INVALID",
        ),
        EmailErr::DraftGenerationConflict(_) => (
            "draft changed on another device; preserve your edits and reload before retrying",
            "DRAFT_VERSION_CONFLICT",
        ),
        EmailErr::MessageAlreadySent(_) => {
            ("email draft has already been sent", "DRAFT_ALREADY_SENT")
        }
        EmailErr::MessageDeliveryConflict(_) => (
            "cancel scheduled delivery before editing this draft",
            "INVALID",
        ),
        EmailErr::MessageNotFound(_) => ("referenced email message not found", "NOT_FOUND"),
        EmailErr::ThreadNotFound => ("email thread not found", "NOT_FOUND"),
        EmailErr::InboxNotFound => ("email inbox not found", "INBOX_NOT_FOUND"),
        EmailErr::InvalidSender => (
            "address is not a verified sender for this inbox",
            "INVALID_SENDER",
        ),
        EmailErr::SendAsPermissionRequired => (
            "reconnect this inbox to use its sender addresses",
            "NEEDS_REAUTH",
        ),
        EmailErr::SendAsUnavailable => (
            "email sender addresses are unavailable",
            "SEND_AS_UNAVAILABLE",
        ),
        EmailErr::CannotReplyToDraft => ("cannot reply to a draft", "INVALID"),
        EmailErr::Base64DecodeError(_) | EmailErr::Utf8Error(_) => {
            ("email draft body is invalid", "INVALID")
        }
        EmailErr::Unauthorized => ("not authorized to modify email draft", "UNAUTHORIZED"),
        _ => ("email draft mutation failed", "INTERNAL"),
    };
    async_graphql::Error::new(message).extend_with(|_, extensions| extensions.set("code", code))
}

/// Run a write on its own task and wait for it. A request dropped while the
/// write runs (a closed tab, a lost connection) then cannot cancel it before
/// it commits, or between committing the change and handing it to the provider.
pub(crate) async fn run_on_own_task<T: Send + 'static>(
    work: impl Future<Output = T> + Send + 'static,
) -> async_graphql::Result<T> {
    match tokio::spawn(agent_attribution::context::capture(work.in_current_span())).await {
        Ok(output) => Ok(output),
        // A panic unwinds the request as it would have inline, never recovered (CS-57).
        Err(error) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
        Err(_) => {
            tracing::error!("email write task was cancelled before it finished");
            Err(internal_email_error(async_graphql::Error::new(
                "email write did not finish",
            )))
        }
    }
}

/// A failed response may follow a committed write. Preserve its error code so
/// callers can offer an explicit retry using the original idempotent handle.
fn internal_email_error(error: async_graphql::Error) -> async_graphql::Error {
    error.extend_with(|_, extensions| {
        extensions.set("code", "INTERNAL");
    })
}

/// The inbox stayed locked past the lock timeout. The write rolled back, so
/// the client can repeat it once the inbox settles.
fn busy_error(error: &EmailErr) -> async_graphql::Error {
    async_graphql::Error::new(error.to_string()).extend_with(|_, extensions| {
        extensions.set("code", "INBOX_BUSY");
        extensions.set("retryable", true);
    })
}

fn mutation_error(error: &EmailErr) -> async_graphql::Error {
    if matches!(error, EmailErr::Contended) {
        return busy_error(error);
    }
    let message = match error {
        EmailErr::ThreadNotFound | EmailErr::ThreadEmpty => "email thread not found",
        EmailErr::LabelNotFound => "email label not found",
        EmailErr::EmptyProviderLabelId => "email label is invalid",
        EmailErr::ThreadHasNoInboundMessages => {
            "thread has no received messages and cannot be unarchived"
        }
        EmailErr::Unauthorized => "not authorized to update email thread",
        EmailErr::TooManyThreads(_) => "too many email threads in one request",
        _ => "email thread mutation failed",
    };
    async_graphql::Error::new(message)
}

async fn reload_thread<O: EmailThreadMutationOutput>(
    ctx: &Context<'_>,
    user_id: MacroUserIdStr<'static>,
    thread_id: Uuid,
) -> async_graphql::Result<O::Thread> {
    O::load_email_thread(ctx, user_id, thread_id)
        .await
        .map_err(internal_email_error)?
        .ok_or_else(|| {
            // The primary-backed lookup completed, but the thread can be gone
            // (deleted, or no longer in the caller's inboxes) even after the
            // write committed. Repeating that write cannot recover the reply and
            // blocks every later queued mutation, including unrelated
            // notification reads.
            async_graphql::Error::new("updated email thread is unavailable")
                .extend_with(|_, extensions| extensions.set("code", "NOT_FOUND"))
        })
}

/// GraphQL email mutations.
#[Object]
impl<S, O> GraphqlEmailMutation<S, O>
where
    S: EmailMutationService,
    O: EmailThreadMutationOutput,
{
    /// Mark an accessible email thread as seen and return its authoritative cache record.
    #[tracing::instrument(skip_all, err(Debug))]
    async fn mark_email_thread_seen(
        &self,
        ctx: &Context<'_>,
        input: MarkEmailThreadSeenInput,
    ) -> async_graphql::Result<O::Thread> {
        let user_id = require_authenticated_user(ctx)?;
        let thread_id = parse_id(input.thread_id, "threadId")?;
        let service = Arc::clone(ctx.data::<Arc<S>>()?);
        let writer = user_id.clone();

        run_on_own_task(async move { service.mark_email_thread_seen(writer, thread_id).await })
            .await?
            .map_err(|error| {
                tracing::error!(
                    error = ?error,
                    user_id = %user_id,
                    %thread_id,
                    "failed to mark email thread seen"
                );
                mutation_error(&error)
            })?;

        reload_thread::<O>(ctx, user_id, thread_id).await
    }

    /// Mark an accessible email thread unread and return its authoritative cache record.
    #[tracing::instrument(skip_all, err(Debug))]
    async fn mark_email_thread_unread(
        &self,
        ctx: &Context<'_>,
        input: MarkEmailThreadUnreadInput,
    ) -> async_graphql::Result<O::Thread> {
        let user_id = require_authenticated_user(ctx)?;
        let thread_id = parse_id(input.thread_id, "threadId")?;
        let service = Arc::clone(ctx.data::<Arc<S>>()?);
        let writer = user_id.clone();

        run_on_own_task(async move { service.mark_email_thread_unread(writer, thread_id).await })
            .await?
            .map_err(|error| {
                tracing::error!(
                    error = ?error,
                    user_id = %user_id,
                    %thread_id,
                    "failed to mark email thread unread"
                );
                mutation_error(&error)
            })?;

        reload_thread::<O>(ctx, user_id, thread_id).await
    }

    /// Set provider-neutral mailbox state and return the authoritative thread.
    #[tracing::instrument(skip_all, err(Debug))]
    async fn set_email_thread_state(
        &self,
        ctx: &Context<'_>,
        input: SetEmailThreadStateInput,
    ) -> async_graphql::Result<O::Thread> {
        use email_core::models::mailbox_action::MailboxAction;
        let user = require_authenticated_user(ctx)?;
        let thread = parse_id(input.thread_id, "threadId")?;
        let action = match input.field {
            EmailThreadStateField::Read => MailboxAction::Read(input.value),
            EmailThreadStateField::Starred => MailboxAction::Flagged(input.value),
            EmailThreadStateField::Trashed => MailboxAction::Trashed(input.value),
            EmailThreadStateField::Junk => MailboxAction::Junk(input.value),
        };
        let service = Arc::clone(ctx.data::<Arc<S>>()?);
        let writer = user.clone();
        run_on_own_task(
            async move { service.set_email_thread_state(writer, thread, action).await },
        )
        .await?
        .map_err(|e| mutation_error(&e))?;
        reload_thread::<O>(ctx, user, thread).await
    }

    /// Set folder membership and acknowledge each thread independently of
    /// loading its updated Mail row.
    #[tracing::instrument(skip_all, err(Debug))]
    async fn set_email_thread_folder_states(
        &self,
        ctx: &Context<'_>,
        input: SetEmailThreadFolderStatesInput,
    ) -> async_graphql::Result<Vec<EmailThreadFolderOutcome<O>>> {
        folders::set_folder_states::<S, O>(ctx, input).await
    }

    /// Resolve an email write conflict and return the current canonical thread.
    #[tracing::instrument(skip_all, err(Debug))]
    async fn resolve_email_message_operation(
        &self,
        ctx: &Context<'_>,
        input: ResolveEmailMessageOperationInput,
    ) -> async_graphql::Result<O::Thread> {
        use {
            email_core::models::mailbox_operation::MessageResolutionAction,
            email_core::models::mailbox_operation::MessageResolutionRequest,
        };
        let user = require_authenticated_user(ctx)?;
        let message_id = parse_id(input.message_id, "messageId")?;
        let revision = input
            .revision
            .parse::<i64>()
            .ok()
            .filter(|value| *value > 0)
            .ok_or_else(|| async_graphql::Error::new("invalid operation revision"))?;
        let action = match input.action {
            EmailMessageResolutionAction::KeepLocal => MessageResolutionAction::KeepLocal,
            EmailMessageResolutionAction::UseProvider => MessageResolutionAction::UseProvider,
            EmailMessageResolutionAction::Recheck => MessageResolutionAction::Recheck,
            EmailMessageResolutionAction::RetrySend => MessageResolutionAction::RetrySend,
        };
        let thread = ctx
            .data::<Arc<S>>()?
            .resolve_email_message_operation(
                user.clone(),
                MessageResolutionRequest {
                    message_id,
                    revision,
                    remote_version: input.remote_version,
                    action,
                    accept_duplicate_risk: input.accept_duplicate_risk,
                },
            )
            .await
            .map_err(|error| mutation_error(&error))?;
        reload_thread::<O>(ctx, user, thread).await
    }

    /// Set archive-based Done and return the primary-backed canonical thread.
    #[tracing::instrument(skip_all, err(Debug))]
    async fn set_email_thread_archived(
        &self,
        ctx: &Context<'_>,
        input: SetEmailThreadArchivedInput,
    ) -> async_graphql::Result<O::Thread> {
        let user_id = require_authenticated_user(ctx)?;
        let thread_id = parse_id(input.thread_id, "threadId")?;
        let service = Arc::clone(ctx.data::<Arc<S>>()?);
        let writer = user_id.clone();
        let archived = input.archived;
        run_on_own_task(async move {
            service
                .set_email_thread_archived(writer, thread_id, archived)
                .await
        })
        .await?
        .map_err(|error| {
            tracing::error!(
                error = ?error,
                %user_id,
                %thread_id,
                "failed to set email thread archive state"
            );
            mutation_error(&error)
        })?;
        reload_thread::<O>(ctx, user_id, thread_id).await
    }

    /// Set archive-based Done on many threads with one provider write per
    /// inbox. Returns the threads that could not change and the
    /// primary-backed record of every requested thread the caller can load.
    #[tracing::instrument(skip_all, err(Debug), fields(thread_count = input.thread_ids.len()))]
    async fn set_email_threads_archived(
        &self,
        ctx: &Context<'_>,
        input: SetEmailThreadsArchivedInput,
    ) -> async_graphql::Result<SetEmailThreadsArchivedPayload<O>> {
        let user_id = require_authenticated_user(ctx)?;
        let thread_ids = input
            .thread_ids
            .into_iter()
            .map(|id| parse_id(id, "threadIds"))
            .collect::<async_graphql::Result<Vec<_>>>()?;
        let service = Arc::clone(ctx.data::<Arc<S>>()?);
        let writer = user_id.clone();
        let archived = input.archived;
        let result = run_on_own_task(async move {
            service
                .set_email_threads_archived(writer, thread_ids, archived)
                .await
        })
        .await?
        .map_err(|error| {
            tracing::error!(error = ?error, %user_id, "failed to set email threads archive state");
            mutation_error(&error)
        })?;
        if !result.failed_thread_ids.is_empty() {
            tracing::warn!(failed_thread_ids = ?result.failed_thread_ids, "some email threads kept their archive state");
        }
        // Failed threads reload too, so their unchanged state replaces the
        // client's prediction. A committed thread the reload no longer finds
        // (e.g. deleted) is simply absent, not failed.
        let threads = futures::future::try_join_all(
            result
                .updated_thread_ids
                .iter()
                .chain(&result.failed_thread_ids)
                .map(|thread_id| O::load_email_thread(ctx, user_id.clone(), *thread_id)),
        )
        .await
        .map_err(internal_email_error)?;
        Ok(SetEmailThreadsArchivedPayload {
            threads: threads.into_iter().flatten().collect(),
            failed_thread_ids: result
                .failed_thread_ids
                .iter()
                .map(|thread_id| ID(thread_id.to_string()))
                .collect(),
        })
    }

    /// Add or remove one label from an accessible email thread and return its authoritative cache record.
    #[tracing::instrument(skip_all, err(Debug))]
    async fn update_email_thread_label(
        &self,
        ctx: &Context<'_>,
        input: UpdateEmailThreadLabelInput,
    ) -> async_graphql::Result<O::Thread> {
        let user_id = require_authenticated_user(ctx)?;
        let thread_id = parse_id(input.thread_id, "threadId")?;
        let label_id = parse_id(input.label_id, "labelId")?;
        let service = Arc::clone(ctx.data::<Arc<S>>()?);
        let writer = user_id.clone();
        let value = input.value;

        run_on_own_task(async move {
            service
                .update_email_thread_label(writer, thread_id, label_id, value)
                .await
        })
        .await?
        .map_err(|error| {
            tracing::error!(
                error = ?error,
                user_id = %user_id,
                %thread_id,
                %label_id,
                value = input.value,
                "failed to update email thread label"
            );
            mutation_error(&error)
        })?;

        reload_thread::<O>(ctx, user_id, thread_id).await
    }

    /// Enqueue a message from a caller-accessible inbox using a verified sender.
    /// Delivery uses the existing undo window and worker, not the offline mutation queue.
    #[tracing::instrument(skip_all, err(Debug))]
    async fn send_email_message(
        &self,
        ctx: &Context<'_>,
        input: SendEmailMessageInput,
    ) -> async_graphql::Result<SendEmailMessagePayload> {
        send::send::<S>(ctx, input).await
    }

    /// Create or update an email draft and return its thread's authoritative
    /// cache record. The client-generated handle resolves through a
    /// caller-scoped mapping to a server-minted row, so a save replayed from
    /// the offline mutation queue converges instead of duplicating.
    #[tracing::instrument(skip_all, err(Debug))]
    async fn save_email_draft(
        &self,
        ctx: &Context<'_>,
        input: SaveEmailDraftInput,
    ) -> async_graphql::Result<SaveEmailDraftPayload<O>> {
        let user_id = require_authenticated_user(ctx)?;
        let link_id = input
            .link_id
            .clone()
            .map(|id| parse_id(id, "linkId"))
            .transpose()?;
        let draft_input = draft_input_from_graphql(input)?;
        let service = ctx.data::<Arc<S>>()?;

        let saved = service
            .save_email_draft(user_id.clone(), link_id, draft_input)
            .await
            .map_err(|error| {
                tracing::error!(
                    error = ?error,
                    user_id = %user_id,
                    "failed to save email draft"
                );
                draft_mutation_error(&error)
            })?;

        let draft_id = saved.draft.db_id;
        let thread = reload_thread::<O>(ctx, user_id, saved.draft.thread_db_id)
            .await
            .map_err(internal_email_error)?;
        Ok(SaveEmailDraftPayload {
            draft_id,
            draft: GraphqlSoupEmailMessage::from_content(EmailContentMessage::from(
                saved_draft_message(saved),
            )),
            thread,
        })
    }

    /// Delete an email draft. Idempotent: deleting an ID that is already
    /// gone succeeds with `deleted: false`, so a delete replayed from the
    /// offline mutation queue lands cleanly however late it arrives.
    /// Deleting a draft that has since been sent fails with
    /// `DRAFT_ALREADY_SENT`.
    #[tracing::instrument(skip_all, err(Debug))]
    async fn delete_email_draft(
        &self,
        ctx: &Context<'_>,
        input: DeleteEmailDraftInput,
    ) -> async_graphql::Result<DeleteEmailDraftPayload<O>> {
        let user_id = require_authenticated_user(ctx)?;
        let draft_id = parse_id(input.draft_id, "draftId")?;
        let service = Arc::clone(ctx.data::<Arc<S>>()?);
        let owner = user_id.clone();
        let expected_generation = input.draft_generation.unwrap_or(0);

        let deleted = run_on_own_task(async move {
            service
                .delete_email_draft(owner, draft_id, expected_generation)
                .await
        })
        .await?
        .map_err(|error| {
            tracing::error!(
                error = ?error,
                user_id = %user_id,
                %draft_id,
                "failed to delete email draft"
            );
            draft_mutation_error(&error)
        })?;

        let thread = match deleted.thread_id.filter(|_| !deleted.thread_deleted) {
            Some(id) => O::load_email_thread(ctx, user_id, id)
                .await
                .map_err(internal_email_error)?,
            None => None,
        };
        Ok(DeleteEmailDraftPayload {
            thread_id: deleted.thread_id.map(|id| ID(id.to_string())),
            thread,
            draft_id: ID(draft_id.to_string()),
            deleted: deleted.deleted,
            thread_deleted: deleted.thread_deleted,
        })
    }
}

/// Convert transport input into the domain draft input. Drafts carry no
/// actor: attribution happens when the draft is actually sent.
pub(crate) fn draft_input_from_graphql(
    input: SaveEmailDraftInput,
) -> async_graphql::Result<CreateDraftInput> {
    let send_time = input
        .send_time
        .as_deref()
        .map(|raw| {
            chrono::DateTime::parse_from_rfc3339(raw)
                .map(|time| time.with_timezone(&Utc))
                .map_err(|_| {
                    async_graphql::Error::new("sendTime is not a valid RFC 3339 timestamp")
                        .extend_with(|_, extensions| extensions.set("code", "INVALID"))
                })
        })
        .transpose()?;

    Ok(CreateDraftInput {
        frozen_signature_html: None,
        draft_generation: input.draft_generation.unwrap_or(0),
        sender_email: input
            .sender_email
            .map(|address| {
                macro_user_id::email::EmailStr::try_from(address)
                    .map_err(|_| draft_mutation_error(&EmailErr::InvalidSender))
            })
            .transpose()?,
        db_id: Some(parse_id(input.draft_id, "draftId")?),
        provider_id: input.provider_id,
        replying_to_id: input
            .replying_to_id
            .map(|id| parse_id(id, "replyingToId"))
            .transpose()?,
        provider_thread_id: input.provider_thread_id,
        thread_db_id: input
            .thread_db_id
            .map(|id| parse_id(id, "threadDbId"))
            .transpose()?,
        subject: input.subject,
        to: contacts_from_inputs(input.to),
        cc: contacts_from_inputs(input.cc),
        bcc: contacts_from_inputs(input.bcc),
        body_text: input.body_text,
        body_html: input.body_html,
        body_macro: input.body_macro,
        body_markdown: None,
        headers_json: None,
        send_time,
        include_signature: None,
        actor: None,
        // Handle resolution (and any binding) is owned by the user-scoped
        // save, never by transport input.
        draft_client_binding: None,
        thread_client_binding: None,
    })
}

fn contacts_from_inputs(inputs: Option<Vec<SaveEmailDraftContactInput>>) -> Vec<ContactInfo> {
    inputs
        .unwrap_or_default()
        .into_iter()
        .map(ContactInfo::from)
        .collect()
}
