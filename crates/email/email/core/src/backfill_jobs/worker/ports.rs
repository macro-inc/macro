//! Capabilities needed by backfill admission and operation policy.

use super::{
    BackfillCompletionRepository, BackfillFollowupRepository, BackfillImportRepository,
    BackfillInitRepository, BackfillLifecycleEffects,
};
use crate::backfill_jobs::BackfillJobRepository;
use crate::mailbox::connection::ConnectionSourceError;
use crate::mailbox::inbox_sync::{CrmContactRecipient, ThreadReindexQueue};
use crm_core::{
    email_privacy::EmailContributionMailbox,
    model::{CrmError, DepopulateContactOutcome},
};
use email_api_client_core::models::{EmailApiError, MessageWithCalendarParts};
use email_types::service::{backfill::*, link::Link, pubsub::ProcessingError};
use futures::future::BoxFuture;
use macro_event_broker_core::MacroEventBroker;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

/// A database error's original value and ordered SQLSTATE facts.
#[derive(Debug, thiserror::Error)]
#[error("{source}")]
pub struct BackfillDatabaseError {
    /// Original error, including its complete context chain.
    pub source: anyhow::Error,
    /// Codes in the order their database errors occur in that chain.
    pub sqlstates: Vec<String>,
}

impl ConnectionSourceError for BackfillDatabaseError {
    fn into_original(self) -> anyhow::Error {
        self.source
    }
}

/// The metadata transaction, with commit/rollback mechanics preserved by its adapter.
pub trait BackfillMetadataTransaction: Send {
    /// Update all denormalized thread metadata.
    fn update_metadata(
        &mut self,
        thread: Uuid,
        link: Uuid,
    ) -> impl Future<Output = Result<(), BackfillDatabaseError>> + Send;
    /// Reconcile replying-to references after the messages are stored.
    fn update_replying_to(
        &mut self,
        thread: Uuid,
        link: Uuid,
    ) -> impl Future<Output = Result<(), BackfillDatabaseError>> + Send;
    /// Commit success or roll back the original body failure.
    fn complete(
        self,
        result: Result<(), ProcessingError>,
    ) -> impl Future<Output = Result<(), ProcessingError>> + Send;
}

/// Stored facts and writes; existing job access is reused through `jobs`.
pub trait BackfillRepository:
    BackfillImportRepository
    + BackfillInitRepository
    + BackfillCompletionRepository
    + BackfillFollowupRepository
    + Send
    + Sync
    + 'static
{
    /// Original persistence failures.
    type Err: ConnectionSourceError;
    /// Existing job repository.
    type Jobs: BackfillJobRepository<Err = Self::Err>;
    /// Metadata transaction.
    type Metadata: BackfillMetadataTransaction;
    /// Read and fail jobs through the existing backfill repository.
    fn jobs(&self) -> &Self::Jobs;
    /// Read a link by its identifier.
    fn link(&self, id: Uuid) -> impl Future<Output = Result<Option<Link>, Self::Err>> + Send;
    /// Read the primary address's exact link.
    fn link_by_email(
        &self,
        owner: &str,
        email: &str,
    ) -> impl Future<Output = Result<Option<Link>, Self::Err>> + Send;
    /// Read every link owned by `owner` (primary and secondary) for team teardown.
    fn link_ids_for_owner(
        &self,
        owner: &str,
        primary_email: &str,
    ) -> impl Future<Output = Result<Vec<Uuid>, Self::Err>> + Send {
        async move {
            Ok(self
                .link_by_email(owner, primary_email)
                .await?
                .into_iter()
                .map(|link| link.id)
                .collect())
        }
    }
    /// Read the attachment's existing document mapping.
    fn attachment_document(
        &self,
        link: Uuid,
        attachment: Uuid,
    ) -> impl Future<Output = Result<Option<String>, Self::Err>> + Send;
    /// Whether any remaining message involves a contact.
    fn has_contact_messages(
        &self,
        link: Uuid,
        email: &str,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;
    /// Stored sent-recipient ranges in query order.
    fn sent_contacts(
        &self,
        link: Uuid,
    ) -> impl Future<Output = Result<Vec<CrmContactRecipient>, Self::Err>> + Send;
    /// Stored received-sender ranges in query order.
    fn received_contacts(
        &self,
        link: Uuid,
    ) -> impl Future<Output = Result<Vec<CrmContactRecipient>, Self::Err>> + Send;
    /// Begin the metadata transaction.
    fn begin_metadata(&self) -> impl Future<Output = Result<Self::Metadata, Self::Err>> + Send;
    /// Make the existing completion outbox row eligible for republication.
    fn republish_completion(&self, job: Uuid) -> impl Future<Output = ()> + Send;
}

/// Provider reads used by listing, imports and the sent-contact seed.
pub trait BackfillGmail: Send + Sync + 'static {
    /// Fetch the provider label catalog during initialization.
    fn labels(
        &self,
        link: Uuid,
    ) -> BoxFuture<'_, Result<Vec<email_types::service::label::Label>, EmailApiError>>;
    /// Fetch the provider's thread total during initialization.
    fn thread_count(&self, link: Uuid) -> BoxFuture<'_, Result<u64, EmailApiError>>;
    /// List a provider page without altering its requested size or labels.
    fn list_threads<'a>(
        &'a self,
        link: Uuid,
        limit: u32,
        next: Option<&'a str>,
        labels: &'a [&'a str],
    ) -> BoxFuture<'a, Result<email_api_client_core::models::ThreadListPage, EmailApiError>>;
    /// List recent sent message identifiers.
    fn list_messages<'a>(
        &'a self,
        link: Uuid,
        limit: u32,
        labels: &'a [&'a str],
    ) -> BoxFuture<'a, Result<Vec<String>, EmailApiError>>;
    /// Fetch all messages and calendar parts of a provider thread.
    fn thread<'a>(
        &'a self,
        link: Uuid,
        provider: &'a str,
    ) -> BoxFuture<'a, Result<Vec<MessageWithCalendarParts>, EmailApiError>>;
    /// Fetch one message through the existing Gmail admission gate.
    fn message<'a>(
        &'a self,
        link: Uuid,
        provider: &'a str,
    ) -> BoxFuture<'a, Result<Option<MessageWithCalendarParts>, EmailApiError>>;
}

/// Backfill publication without queue transport types.
pub trait BackfillQueue: ThreadReindexQueue {
    /// Original queue failure.
    type Err: ConnectionSourceError;
    /// Send an ordinary operation.
    fn enqueue(
        &self,
        data: BackfillPubsubMessage,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
    /// Send a deferred operation with its delivery-budget attribute.
    fn defer(
        &self,
        data: &BackfillPubsubMessage,
        seconds: i32,
        deferrals: u32,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
    /// Ask for CRM populations of a mailbox's correspondents.
    fn request_crm_population(
        &self,
        link_id: Uuid,
        contacts: Vec<PopulateCrmContactPayload>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
    /// Send best-effort postcommit contacts without a pending claim, so other
    /// producers cannot be absorbed into a send this caller cannot retry.
    fn enqueue_crm_contacts(
        &self,
        link_id: Uuid,
        contacts: Vec<PopulateCrmContactPayload>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
    /// Queue one page of a mailbox's durable CRM email history.
    fn enqueue_crm_policy_page(
        &self,
        page: email_types::service::backfill::PopulateCrmPolicyPayload,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// Attachment facts preserve the original error for the domain's classification.
#[derive(Debug, thiserror::Error)]
pub enum BackfillUploadError {
    /// The attachment disappeared after it was queued.
    #[error("Attachment was deleted before it could be imported")]
    Deleted,
    /// The provider refused admission.
    #[error("Gmail API rate limit exceeded")]
    RateLimited(EmailApiError),
    /// Another upload failure, with its original error type and formatting.
    #[error(transparent)]
    Failed(anyhow::Error),
}

/// A lease held across one write, retaining its renewal and release behavior.
pub trait BackfillWritePermit: Send {
    /// Hold and renew the lease until the supplied work completes.
    fn hold<F: Future + Send>(self, work: F) -> impl Future<Output = F::Output> + Send
    where
        F::Output: Send;
}

/// Existing progress, upload and publication effects.
pub trait BackfillEffects:
    BackfillImportEffects + BackfillLifecycleEffects + MacroEventBroker + Send + Sync + 'static
{
    /// Drop job progress after a terminal job is observed.
    fn delete_job_progress(&self, job: Uuid) -> impl Future<Output = ()> + Send;
    /// Drop per-thread progress after a terminal message is observed.
    fn delete_thread_progress(&self, job: Uuid, thread: &str) -> impl Future<Output = ()> + Send;
    /// Upload through the original attachment implementation.
    fn upload(
        &self,
        link: &Link,
        payload: &BackfillAttachmentPayload,
    ) -> impl Future<Output = Result<(), BackfillUploadError>> + Send;
    /// Record the recipients of a sent message as known to the owner through
    /// this inbox.
    fn connect(
        &self,
        link: &Link,
        recipients: Vec<MacroUserIdStr<'static>>,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;
    /// Publish a failed-job refresh, best effort.
    fn notify_failed(&self, link: &Link) -> impl Future<Output = ()> + Send;
}

/// CRM's existing domain operations, with their original errors.
pub trait BackfillCrm: Send + Sync + 'static {
    /// Rebuild lost live-mail hints from current eligible history before
    /// population. Historical requests retain their own authority path.
    fn populate_contact_without_hints(
        &self,
        team: &Uuid,
        link: &Link,
        contact: &PopulateCrmContactPayload,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Reauthorize and prepare one bounded policy-history page.
    fn policy_history_page(
        &self,
        payload: &email_types::service::backfill::PopulateCrmPolicyPayload,
    ) -> impl Future<
        Output = Result<Option<crm_core::email_policy_work::EmailPolicyHistoryPage>, CrmError>,
    > + Send;
    /// Apply one address using the original generation, never current consent by substitution.
    fn populate_policy_contact(
        &self,
        payload: &email_types::service::backfill::PopulateCrmPolicyPayload,
        page: &crm_core::email_policy_work::EmailPolicyHistoryPage,
        contact: &crm_core::email_policy_work::EmailPolicyHistoryContact,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;
    /// Durably hand off the next page only after all effects succeeded.
    fn finish_policy_history_page(
        &self,
        payload: &email_types::service::backfill::PopulateCrmPolicyPayload,
        page: &crm_core::email_policy_work::EmailPolicyHistoryPage,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;
    /// The current team, if any.
    fn get_team_id_for_user(
        &self,
        user: &str,
    ) -> impl Future<Output = Result<Option<Uuid>, CrmError>> + Send;
    /// Every team associated with `link` (member team, enrolled shared-inbox teams,
    /// and when `active_only` is false also teams with source rows from `link`).
    fn get_team_ids_for_link(
        &self,
        _link: &Uuid,
        owner: &str,
        _active_only: bool,
    ) -> impl Future<Output = Result<Vec<Uuid>, CrmError>> + Send {
        async move {
            Ok(self
                .get_team_id_for_user(owner)
                .await?
                .into_iter()
                .collect())
        }
    }
    /// Revoke any enrolled promoted shared inbox in `team` left without a live delegate
    /// and return every `(link_id, token)` queued in `crm_email_teardown_queue`.
    fn revoke_orphaned_shared_inboxes_in_team(
        &self,
        _team: &Uuid,
    ) -> impl Future<Output = Result<Vec<(Uuid, i64)>, CrmError>> + Send {
        async { Ok(Vec::new()) }
    }
    /// Fenced orphan teardown for `(team, link)` matching `token`.
    fn depopulate_orphaned_link_in_team(
        &self,
        team: &Uuid,
        link: &Uuid,
        _token: i64,
    ) -> impl Future<Output = Result<(), CrmError>> + Send {
        self.depopulate_link_in_team(team, link)
    }
    /// Fenced departed-member teardown for `(team, departed_user_id, link)`.
    fn depopulate_departed_member_link_in_team(
        &self,
        team: &Uuid,
        _departed_user_id: &str,
        link: &Uuid,
    ) -> impl Future<Output = Result<(), CrmError>> + Send {
        self.depopulate_link_in_team(team, link)
    }
    /// The legacy, uninitialized all-mail consented mailbox, if any.
    fn contribution_mailbox(
        &self,
        team: Uuid,
        user: &str,
    ) -> impl Future<Output = Result<Option<EmailContributionMailbox>, CrmError>> + Send;
    /// Record one contact's interaction under the caller's write lease.
    fn populate_contact(
        &self,
        team: &Uuid,
        link: &Link,
        payload: &PopulateCrmContactPayload,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;
    /// Remove one contact's contribution.
    fn depopulate_contact(
        &self,
        team: &Uuid,
        link: &Uuid,
        email: &str,
    ) -> impl Future<Output = Result<DepopulateContactOutcome, CrmError>> + Send;
    /// Remove the link's contributions within its previous team.
    fn depopulate_link_in_team(
        &self,
        team: &Uuid,
        link: &Uuid,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;
}

/// Import capabilities already used by the backfill preparation and lease paths.
pub trait BackfillImportEffects: crate::mailbox::inbox_sync::InboxSyncPreparation {
    /// Grow the priority-pass completion budget before any thread is enqueued.
    fn add_total_threads(
        &self,
        job: Uuid,
        count: i32,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;
    /// Clear an empty listing's progress, exposing its best-effort failure.
    fn delete_listing_progress(&self, job: Uuid)
    -> impl Future<Output = anyhow::Result<()>> + Send;
    /// A bulk write's current lease, using the existing real-clock implementation.
    type WritePermit: BackfillWritePermit;
    /// Acquire a fleet-wide bulk-write lease.
    fn acquire_write(
        &self,
    ) -> impl Future<Output = Result<Option<Self::WritePermit>, anyhow::Error>> + Send;
    /// Claim the import's one report of label ids Gmail's label list doesn't
    /// name: true for the first caller per job.
    fn claim_unlisted_labels_report(
        &self,
        job: Uuid,
    ) -> impl Future<Output = anyhow::Result<bool>> + Send;
}
