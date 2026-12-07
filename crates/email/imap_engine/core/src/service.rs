//! Link ownership, credential promotion, journal sync and exactly-once send admission.
use super::{models::*, ports::*};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::{DateTime, Duration, Utc};
use email_api_client_core::models::{MessageAction, SendRequest};
use macro_user_id::{cowlike::ArcCowStr, email::Email};
use mailparse::MailHeaderMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::Instrument;
mod host_notifications;
mod recent;
use uuid::Uuid;

const PAGE_SIZE: usize = 500;
const MAX_ATTACHMENT: usize = 25 * 1024 * 1024;

#[derive(Clone, Copy, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
enum AdmissionOutcome {
    Admitted,
    #[strum(serialize = "admission_unavailable")]
    Unavailable,
    #[strum(serialize = "admission_timeout")]
    Timeout,
    #[strum(serialize = "admission_cancelled")]
    Cancelled,
}

/// Required adapters used by the running engine.
pub struct RuntimePorts {
    /// Owner-scoped folder and server preferences.
    pub settings: Arc<dyn super::account_settings::SettingsRepository>,
    /// Delivery of durable mailbox hints to the email host.
    pub notifier: Arc<dyn Notifier>,
    /// Password-free discovery.
    pub discovery: Arc<dyn super::discovery::DiscoveryProvider>,
    /// Host-side configuration changes that wake running accounts.
    pub configuration: Arc<dyn ConfigurationFeed>,
}

/// The SMTP drain a host that sets none gets: inside the 90 seconds email
/// service gives a claimed draft unit after shutdown starts.
pub const DEFAULT_SHUTDOWN_DRAIN: std::time::Duration = std::time::Duration::from_secs(85);

/// Engine orchestrator: binding checks, state transitions and admission. Hosts
/// reach it through the inbound ports in [`super::inbound`].
pub struct Engine {
    verification_key: VerificationScopeKey,
    submission_tasks: TaskTracker,
    shutdown: CancellationToken,
    /// How long an in-flight SMTP submission may keep running once shutdown
    /// starts, so the host process exits inside its stop timeout.
    shutdown_drain: std::time::Duration,
    repository: Arc<dyn Repository>,
    cipher: Arc<dyn CredentialCipher>,
    transport: Arc<dyn MailTransport>,
    settings: Option<Arc<dyn super::account_settings::SettingsRepository>>,
    notifier: Option<Arc<dyn Notifier>>,
    discovery: Option<Arc<dyn super::discovery::DiscoveryProvider>>,
    configuration: Option<Arc<dyn ConfigurationFeed>>,
    idle_policy: std::sync::Mutex<super::adaptive_idle::IdlePolicy>,
    operation_capacity: tokio::sync::Semaphore,
    operation_waiting: std::sync::atomic::AtomicUsize,
    ingestion_capacity: tokio::sync::Semaphore,
    ingestion_waiting: std::sync::atomic::AtomicUsize,
    import_capacity: tokio::sync::Semaphore,
    import_waiting: std::sync::atomic::AtomicUsize,
    wakeups: std::sync::Mutex<BTreeMap<Uuid, (Uuid, Arc<actor::AccountWake>)>>,
    synchronization_capacity: tokio::sync::Semaphore,
    synchronization_waiting: std::sync::atomic::AtomicUsize,
    sync_limits: folder_sync::SyncLimits,
}
impl Engine {
    /// Construct the engine with all runtime adapters.
    pub fn new(
        verification_key: VerificationScopeKey,
        repository: Arc<dyn Repository>,
        cipher: Arc<dyn CredentialCipher>,
        transport: Arc<dyn MailTransport>,
        submission_tasks: TaskTracker,
        shutdown: CancellationToken,
        ports: RuntimePorts,
    ) -> Self {
        let mut engine = Self::build(
            verification_key,
            repository,
            cipher,
            transport,
            submission_tasks,
            shutdown,
        );
        engine.settings = Some(ports.settings);
        engine.notifier = Some(ports.notifier);
        engine.discovery = Some(ports.discovery);
        engine.configuration = Some(ports.configuration);
        engine
    }

    /// An engine over the given ports with no hosts wired, for tests.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn new_for_test(
        verification_key: VerificationScopeKey,
        repository: Arc<dyn Repository>,
        cipher: Arc<dyn CredentialCipher>,
        transport: Arc<dyn MailTransport>,
        submission_tasks: TaskTracker,
        shutdown: CancellationToken,
    ) -> Self {
        Self::build(
            verification_key,
            repository,
            cipher,
            transport,
            submission_tasks,
            shutdown,
        )
    }

    /// Smaller pass budgets, so tests reach a yield with a few thousand messages.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn with_sync_limits(mut self, limits: folder_sync::SyncLimits) -> Self {
        self.sync_limits = limits;
        self
    }

    fn build(
        verification_key: VerificationScopeKey,
        repository: Arc<dyn Repository>,
        cipher: Arc<dyn CredentialCipher>,
        transport: Arc<dyn MailTransport>,
        submission_tasks: TaskTracker,
        shutdown: CancellationToken,
    ) -> Self {
        Self {
            verification_key,
            submission_tasks,
            shutdown,
            shutdown_drain: DEFAULT_SHUTDOWN_DRAIN,
            repository,
            notifier: None,
            settings: None,
            discovery: None,
            configuration: None,
            operation_capacity: tokio::sync::Semaphore::new(16),
            operation_waiting: Default::default(),
            ingestion_capacity: tokio::sync::Semaphore::new(4),
            ingestion_waiting: Default::default(),
            import_capacity: tokio::sync::Semaphore::new(2),
            import_waiting: Default::default(),
            wakeups: Default::default(),
            synchronization_capacity: tokio::sync::Semaphore::new(usize::from(
                SyncConcurrency::DEFAULT.get(),
            )),
            synchronization_waiting: Default::default(),
            sync_limits: folder_sync::SyncLimits::default(),
            idle_policy: std::sync::Mutex::new(super::adaptive_idle::IdlePolicy::new()),
            cipher,
            transport,
        }
    }

    /// Keep an admitted submission alive when its caller stops waiting: it
    /// runs on the engine's task tracker, which shutdown drains.
    pub(crate) async fn submit_tracked(
        self: Arc<Self>,
        binding: Binding,
        class: OperationClass,
        id: MessageId,
    ) -> Result<Reply, Error> {
        let engine = self.clone();
        self.submission_tasks
            .spawn(
                async move {
                    engine
                        .perform(binding, Operation::Submit { id }, class)
                        .await
                }
                .in_current_span(),
            )
            .await
            .map_err(|error| {
                tracing::error!(
                    is_panic = error.is_panic(),
                    "tracked SMTP task ended unexpectedly"
                );
                Error::ConnectionUnavailable
            })?
    }

    /// Bound how long an in-flight SMTP submission keeps running after
    /// shutdown starts. The host derives it from its process stop timeout.
    pub fn with_shutdown_drain(mut self, drain: std::time::Duration) -> Self {
        self.shutdown_drain = drain;
        self
    }

    /// Set the bounded sync concurrency at composition, without reducing account coverage.
    pub fn with_sync_concurrency(mut self, concurrency: SyncConcurrency) -> Self {
        self.synchronization_capacity = tokio::sync::Semaphore::new(usize::from(concurrency.get()));
        self
    }

    /// Read sanitized setup and routing preferences for this exact live binding.
    pub async fn account_mail_settings(
        &self,
        binding: Binding,
    ) -> Result<super::account_settings::AccountMailSettings, Error> {
        let settings = self.settings.as_ref().ok_or(Error::ConnectionUnavailable)?;
        let (owner, ciphertext) = settings.credentials_for_settings(binding).await?;
        let credentials = self
            .cipher
            .decrypt(binding.link_id, &owner, &ciphertext)
            .await?;
        let preferences = settings.preferences(binding).await?;
        let folders = settings.folders(binding).await?;
        super::account_settings::AccountMailSettings::new(&credentials, folders, &preferences)
    }
    /// Conditionally change only roles/watches belonging to this mailbox catalog.
    pub async fn update_mail_settings(
        &self,
        binding: Binding,
        input: super::account_settings::UpdateFolderSettings,
    ) -> Result<super::account_settings::AccountMailSettings, Error> {
        let settings = self.settings.as_ref().ok_or(Error::ConnectionUnavailable)?;
        let _ = settings.credentials_for_settings(binding).await?;
        let folders = settings.folders(binding).await?;
        input.validate(folders.iter().map(|entry| &entry.folder))?;
        settings.update(binding, &input).await?;
        self.wake_account(binding.link_id);
        self.account_mail_settings(binding).await
    }

    /// Use `settings` for account mail settings, for tests.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn with_settings(
        mut self,
        settings: Arc<dyn super::account_settings::SettingsRepository>,
    ) -> Self {
        self.settings = Some(settings);
        self
    }

    /// Send host notifications to `notifier`, for tests.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn with_notifier(mut self, notifier: Arc<dyn Notifier>) -> Self {
        self.notifier = Some(notifier);
        self
    }

    /// Pure embedded-catalog discovery, also used when no network adapter is configured.
    pub fn discover(email: &Email<ArcCowStr<'_>>) -> Result<Discovery, Error> {
        super::discovery::discover(email)
    }
    /// Password-free discovery through catalog, MX, ISPDB and guarded advertisements.
    pub(crate) async fn discover_remote(
        &self,
        email: &Email<ArcCowStr<'_>>,
    ) -> Result<Discovery, Error> {
        match &self.discovery {
            Some(discovery) => discovery.discover(email).await,
            None => Self::discover(email),
        }
    }
    /// Probe and encrypt credentials, bound to an authenticated owner and expiry.
    #[tracing::instrument(skip_all, err)]
    pub(crate) async fn verify(&self, input: VerifyRequest) -> Result<Verification, Error> {
        if input.user_id.is_empty()
            || input.imap.password.0.len() > 1024
            || input.smtp.password.0.len() > 1024
        {
            return Err(Error::Invalid);
        }
        if !input.confirmed_hosts.contains(&input.imap.endpoint.host)
            || !input.confirmed_hosts.contains(&input.smtp.endpoint.host)
        {
            return Err(Error::Forbidden);
        }
        let admission = verification::admission(&input, &self.verification_key)?;
        self.repository
            .admit_verification(&admission.attempts, &admission.failures)
            .await?;
        let mut credentials = Credentials {
            features: None,
            binding: None,
            user_id: input.user_id.clone(),
            email: input.email.0.as_ref().to_owned(),
            imap: input.imap,
            smtp: input.smtp,
        };
        credentials.features = match self.transport.verify_features(&credentials).await {
            Err(Error::CredentialsRejected) => {
                // The rejection is the answer even if counting it fails.
                let _ = self
                    .repository
                    .record_verification_failure(&admission.failures)
                    .await
                    .inspect_err(|error| {
                        tracing::warn!(error = ?error, "IMAP verification failure was not counted");
                    });
                return Err(Error::CredentialsRejected);
            }
            result => result?,
        };
        let verification = Verification {
            id: Uuid::now_v7(),
            expires_at: Utc::now() + Duration::minutes(15),
        };
        let ciphertext = self
            .cipher
            .encrypt(verification.id, &input.user_id, &credentials)
            .await?;
        self.repository
            .put_verification(VerifiedAccount {
                verification: verification.clone(),
                user_id: input.user_id,
                ciphertext,
                consumed_by: None,
            })
            .await?;
        Ok(verification)
    }
    /// Promote only the original owner's verification and re-encrypt under the permanent link context.
    #[tracing::instrument(skip_all, fields(link_id = %link), err)]
    pub(crate) async fn connect(
        &self,
        link: Uuid,
        input: ConnectRequest,
    ) -> Result<Binding, Error> {
        let v = self.repository.verification(input.verification_id).await?;
        if v.user_id != input.owner_user_id
            || (v.verification.expires_at <= Utc::now() && v.consumed_by != Some(link))
            || v.consumed_by.is_some_and(|other| other != link)
        {
            return Err(Error::Forbidden);
        }
        let binding = Binding {
            link_id: link,
            sync_generation: input.sync_generation,
            grant_generation: input.grant_generation,
        };
        if v.consumed_by == Some(link) {
            self.repository
                .connect(binding, &v.user_id, None, input.verification_id)
                .await?;
            return Ok(binding);
        }
        let mut credentials = self
            .cipher
            .decrypt(v.verification.id, &v.user_id, &v.ciphertext)
            .await?;
        credentials.binding = Some(binding);
        let ciphertext = self.cipher.encrypt(link, &v.user_id, &credentials).await?;
        self.repository
            .connect(binding, &v.user_id, Some(ciphertext), input.verification_id)
            .await?;
        Ok(binding)
    }
    /// Disconnect only this exact credential generation. Stored secrets are deleted, not revoked upstream.
    pub(crate) async fn delete(&self, binding: Binding) -> Result<(), Error> {
        self.transport.disconnect(binding).await?;
        self.repository.delete(binding).await
    }
    /// Current scheduler work, already filtered to active links.
    pub(crate) async fn bindings(&self, retained_links: &[Uuid]) -> Result<Vec<Binding>, Error> {
        self.report_admission_saturation();
        self.transport.maintenance().await;
        let limit = AccountCapacity::DEFAULT.binding_limit(retained_links.len())?;
        self.repository.bindings(limit, retained_links).await
    }

    // Shutdown can refuse a new attempt, but must not turn an earlier durable
    // Unknown into proof of non-delivery. This uses the existing scoped read;
    // it neither acquires a command lease nor opens a provider connection.
    async fn submission_during_shutdown(
        &self,
        binding: Binding,
        id: &MessageId,
    ) -> Result<SubmissionOutcome, Error> {
        let account = self
            .repository
            .read_scoped(
                binding,
                StateSelection::Draft {
                    id: id.clone(),
                    reply_to: None,
                },
            )
            .await?;
        self.repository.validate_read(&account).await?;
        match account
            .state
            .drafts
            .get(id)
            .and_then(|draft| draft.submission.as_ref())
        {
            Some(outcome) => Ok(outcome.clone()),
            None => Err(Error::ShuttingDown),
        }
    }

    /// Perform an operation using the trusted caller's workload class.
    #[tracing::instrument(skip_all, fields(operation.busy_retry_count = tracing::field::Empty), err)]
    pub(crate) async fn perform(
        &self,
        binding: Binding,
        operation: Operation,
        class: OperationClass,
    ) -> Result<Reply, Error> {
        if let Operation::RecentInbox { limit } = operation {
            return self
                .read_recent_inbox(binding, limit, class)
                .await
                .map(Reply::Messages);
        }
        let retryable = operation.access() == OperationAccess::Read
            || matches!(&operation, Operation::Apply { .. });
        if !retryable {
            return self
                .execute_with_owner(binding, operation, class, None)
                .await;
        }
        let result = self
            .execute_with_owner(binding, operation.clone(), class, None)
            .await;
        if matches!(&result, Err(Error::AccountBusy)) {
            // The first attempt has dropped its global slot and DB snapshot.
            // Give a short burst one retry without holding either resource.
            // Apply only propagates AccountBusy before its first provider write;
            // Submit and all other command operations are excluded.
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            let result = self
                .execute_with_owner(binding, operation, class, None)
                .await;
            tracing::Span::current().record("operation.busy_retry_count", 1i64);
            result
        } else {
            tracing::Span::current().record("operation.busy_retry_count", 0i64);
            result
        }
    }

    async fn execute_owned_sync(
        &self,
        binding: Binding,
        owner: Uuid,
        stopped: &tokio_util::sync::CancellationToken,
        scope: SyncScope,
    ) -> Result<folder_sync::PassOutcome, Error> {
        match self
            .execute_with_owner(
                binding,
                Operation::Sync { scope },
                OperationClass::Interactive,
                Some((owner, stopped.clone())),
            )
            .await?
        {
            Reply::Synced(outcome) => Ok(outcome),
            other => Err(other.unexpected()),
        }
    }

    #[tracing::instrument(skip_all, name = "execute", fields(link_id = %binding.link_id), err)]
    async fn execute_with_owner(
        &self,
        binding: Binding,
        operation: Operation,
        class: OperationClass,
        owner: Option<(Uuid, tokio_util::sync::CancellationToken)>,
    ) -> Result<Reply, Error> {
        let synchronizing = matches!(operation, Operation::Sync { .. });
        let submitting = matches!(operation, Operation::Submit { .. });
        let reading = operation.access() == OperationAccess::Read;
        let submission_deadline = tokio::time::Instant::now() + SUBMISSION_PRE_BODY_BUDGET;
        let stopped = owner
            .as_ref()
            .map(|(_, stopped)| stopped.clone())
            .unwrap_or_default();
        let capacity = if let Operation::Submit { id } = &operation {
            tokio::select! {
                biased;
                _ = self.shutdown.cancelled() => {
                    return self
                        .submission_during_shutdown(binding, id)
                        .await
                        .map(Reply::Submission);
                }
                capacity = self.admit_capacity(&operation, class, submission_deadline) => capacity?,
            }
        } else {
            tokio::select! {
                biased;
                _ = stopped.cancelled() => return Err(Error::Conflict),
                capacity = self.admit_capacity(&operation, class, submission_deadline) => capacity?,
            }
        };
        let mut account = None;
        let mut hint_pending_before = false;
        let work = async {
            // A queued actor must still own the connection immediately before
            // loading state and opening a provider session.
            if let Some((owner, _)) = owner
                && !self.repository.claim_owner(binding, owner).await?
            {
                return Err(Error::Conflict);
            }
            let selection = sync::selection(&operation)?;
            // Drain acquisition before observing owner cancellation, so a command
            // lease returned by the repository always reaches fenced cleanup.
            account = Some(if reading {
                self.repository.read_scoped(binding, selection).await?
            } else {
                self.repository.acquire_scoped(binding, selection).await?
            });
            let account = account.as_mut().ok_or(Error::ConnectionUnavailable)?;
            hint_pending_before = account.state.notification_pending;
            if let Some(error) = account.state.credential_issue() {
                return Err(error);
            }
            tokio::select! {
                biased;
                _ = stopped.cancelled() => Err(Error::Conflict),
                result = self.execute_leased(account, operation, submission_deadline) => result,
            }
        };
        let result = if synchronizing {
            match tokio::time::timeout(SYNC_ROUND_BUDGET, work).await {
                Ok(result) => result,
                Err(_) => {
                    tracing::warn!(
                        sync.deadline_exceeded = true,
                        "IMAP synchronization work exceeded its budget"
                    );
                    Err(Error::ConnectionUnavailable)
                }
            }
        } else {
            work.await
        };
        if synchronizing
            && result.is_ok()
            && let Some(account) = account.as_mut()
        {
            self.reconcile_sent_after_sync(account, &stopped).await;
        }
        // Release the expensive sync slot before bounded lease cleanup; queued
        // accounts must not wait for another account's cleanup query.
        drop(capacity);
        let Some(account) = account else {
            return result;
        };
        if reading {
            // The snapshot/connection is already released before MIME IO. Check
            // authorization again before exposing the settled result.
            self.repository.validate_read(&account).await?;
            return result;
        }
        let release = self.repository.release(&account).await;
        if release.is_ok()
            && !hint_pending_before
            && let Err(error) = self.notify_after_release(&account).await
        {
            tracing::warn!(?error, "IMAP wakeup remains pending");
        }
        if submitting {
            if let Err(error) = release {
                tracing::warn!(?error, "IMAP submission lease cleanup failed");
            }
            return result;
        }
        match result {
            Ok(value) => {
                release?;
                Ok(value)
            }
            Err(error) => Err(error),
        }
    }

    /// Submit on the caller's task, for tests whose engine is not shared.
    #[cfg(any(test, feature = "test-utils"))]
    pub async fn submit_untracked(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
    ) -> Result<SubmissionOutcome, Error> {
        match self
            .perform(binding, Operation::Submit { id: id.to_owned() }, class)
            .await?
        {
            Reply::Submission(outcome) => Ok(outcome),
            other => Err(other.unexpected()),
        }
    }
    /// Run one pass under an already admitted lease at a chosen time (tests drive timers).
    #[cfg(any(test, feature = "test-utils"))]
    pub async fn sync_at(
        &self,
        binding: Binding,
        scope: SyncScope,
        now: DateTime<Utc>,
    ) -> Result<(), Error> {
        let mut account = self
            .repository
            .acquire_scoped(binding, StateSelection::Sync)
            .await?;
        let result = self.sync_pass(&mut account, &scope, now).await;
        self.repository.release(&account).await?;
        result.map(|_| ())
    }

    /// Like `sync_at`, reporting whether the pass yielded.
    #[cfg(any(test, feature = "test-utils"))]
    pub async fn sync_outcome_at(
        &self,
        binding: Binding,
        scope: SyncScope,
        now: DateTime<Utc>,
    ) -> Result<folder_sync::PassOutcome, Error> {
        let mut account = self
            .repository
            .acquire_scoped(binding, StateSelection::Sync)
            .await?;
        let result = self.sync_pass(&mut account, &scope, now).await;
        self.repository.release(&account).await?;
        result
    }

    async fn read_message(&self, a: &Account, id: &MessageId) -> Result<Option<Message>, Error> {
        let Some(mut message) = a.state.messages.get(id).cloned() else {
            return Ok(None);
        };
        if !message.source_complete {
            if message.size > MAX_MESSAGE_SOURCE_BYTES {
                return Err(Error::MessageTooLarge);
            }
            // The canonical folder's copy, else any other live copy: every hydrated
            // locator names its own message in the mailbox it was indexed from, so
            // a canonical folder being rebuilt does not make the message unreadable.
            let live = |l: &&Location| {
                l.message_id == *id && l.uid.is_some() && a.state.folders.contains_key(&l.folder_id)
            };
            let location = a
                .state
                .locations
                .iter()
                .filter(live)
                .find(|l| l.folder_id == message.folder_id)
                .or_else(|| a.state.locations.iter().find(live))
                .ok_or(Error::ConnectionUnavailable)?;
            let folder = a
                .state
                .folders
                .get(&location.folder_id)
                .ok_or(Error::NotFound)?;
            let credentials = self
                .cipher
                .decrypt(a.binding.link_id, &a.user_id, &a.ciphertext)
                .await?;
            let source = self
                .transport
                .source(
                    &credentials,
                    &folder.path,
                    location.uid_validity.ok_or(Error::ConnectionUnavailable)?,
                    location.uid.ok_or(Error::ConnectionUnavailable)?,
                )
                .await?;
            if source.len()
                > usize::try_from(MAX_MESSAGE_SOURCE_BYTES).map_err(|_| Error::Invalid)?
            {
                return Err(Error::MessageTooLarge);
            }
            message.classification = Some(super::bounce::classify(&source));
            message.mime_base64 = STANDARD.encode(source);
            message.source_complete = true;
        }
        Ok(Some(message))
    }
    async fn execute_leased(
        &self,
        a: &mut Account,
        op: Operation,
        submission_deadline: tokio::time::Instant,
    ) -> Result<Reply, Error> {
        match op {
            Operation::Folders => {
                if a.state.folders.is_empty() {
                    return Err(Error::ConnectionUnavailable);
                }
                Ok(Reply::Folders(
                    a.state.folders.values().map(|f| f.folder.clone()).collect(),
                ))
            }
            Operation::Sync { scope } => {
                Ok(Reply::Synced(self.sync_pass(a, &scope, Utc::now()).await?))
            }
            Operation::Changes { folder, position } => Ok(Reply::Changes(changes(
                &a.state,
                &folder,
                position.as_ref(),
            )?)),
            Operation::Message { id } => Ok(Reply::Message(self.read_message(a, &id).await?)),
            Operation::Organization { id } => {
                Ok(Reply::Message(a.state.messages.get(&id).cloned()))
            }
            Operation::LiveOrganization { id } => {
                Ok(Reply::Message(self.read_organization(a, &id).await?))
            }
            // Batch contention retries retain completed bodies outside the
            // global slot; perform dispatches this separate use case.
            Operation::RecentInbox { .. } => Err(Error::Invalid),
            Operation::Attachment { id, part } => {
                let m = self.read_message(a, &id).await?.ok_or(Error::NotFound)?;
                let raw = STANDARD
                    .decode(&m.mime_base64)
                    .map_err(|_| Error::ConnectionUnavailable)?;
                let parsed = mailparse::parse_mail(&raw).map_err(|_| Error::Invalid)?;
                let mut p = &parsed;
                if let PartPath::Nested(levels) = &part {
                    for level in levels {
                        p = p
                            .subparts
                            .get(usize::from(level.get()) - 1)
                            .ok_or(Error::NotFound)?;
                    }
                }
                Ok(Reply::Bytes(p.get_body_raw().map_err(|_| Error::Invalid)?))
            }
            Operation::Apply { id, request } => self
                .apply_organization(a, id, request)
                .await
                .map(Reply::Receipt),
            Operation::GetDraft { id } => {
                if a.state
                    .drafts
                    .get(&id)
                    .is_some_and(|d| d.submission == Some(SubmissionOutcome::Unknown))
                {
                    let credentials = self
                        .cipher
                        .decrypt(a.binding.link_id, &a.user_id, &a.ciphertext)
                        .await?;
                    self.reconcile_submission(a, &credentials, &id).await?;
                }
                Ok(Reply::MaybeDraft(
                    a.state.drafts.get(&id).map(|d| d.draft.clone()),
                ))
            }
            Operation::FindDrafts { correlation } => Ok(Reply::Drafts(
                a.state
                    .drafts
                    .values()
                    .filter(|d| d.input.correlation == correlation)
                    .map(|d| d.draft.clone())
                    .collect(),
            )),
            Operation::CreateDraft { input } => {
                let id = MessageId::new(format!("m:{}", input.correlation))?;
                if let Some(existing) = a.state.drafts.get(&id) {
                    return Ok(Reply::Draft(existing.draft.clone()));
                }
                let draft = new_draft(&a.state, id.clone(), input)?;
                let output = Reply::Draft(draft.draft.clone());
                a.state.drafts.insert(id, draft);
                self.repository.save(a).await?;
                Ok(output)
            }
            Operation::UpdateDraft { id, version, input } => {
                let existing = a.state.drafts.get(&id).ok_or(Error::NotFound)?;
                if existing.draft.version != version
                    || !existing.draft.is_draft
                    || existing.submission.is_some()
                    || existing.input.correlation != input.correlation
                    || existing.input.revision > input.revision
                {
                    return Err(Error::Conflict);
                }
                let attachments = existing.attachments.clone();
                let mut draft = new_draft(&a.state, id.clone(), input)?;
                draft.attachments = attachments;
                let output = Reply::Draft(draft.draft.clone());
                a.state.drafts.insert(id, draft);
                self.repository.save(a).await?;
                Ok(output)
            }
            Operation::DeleteDraft { id, version } => {
                if let Some(draft) = a.state.drafts.get(&id)
                    && (draft.draft.version != version || draft.submission.is_some())
                {
                    return Err(Error::Conflict);
                }
                a.state.drafts.remove(&id);
                a.state.uploads.retain(|_, u| u.draft_id != id);
                self.repository.save(a).await?;
                Ok(Reply::Done)
            }
            Operation::Attachments { id } => {
                let draft = a.state.drafts.get(&id).ok_or(Error::NotFound)?;
                Ok(Reply::Attachments(
                    draft
                        .attachments
                        .values()
                        .map(attachment_metadata)
                        .collect::<Result<Vec<_>, _>>()?,
                ))
            }
            Operation::AddAttachment { id, input } => {
                let metadata = attachment_metadata(&input)?;
                let draft = editable(&mut a.state, &id)?;
                if let Some(existing) = draft.attachments.get(&input.content_id)
                    && existing.data_base64 != input.data_base64
                {
                    return Err(Error::Conflict);
                }
                draft.attachments.insert(input.content_id.clone(), input);
                self.repository.save(a).await?;
                Ok(Reply::Attachment(metadata))
            }
            Operation::DeleteAttachment { id, attachment } => {
                editable(&mut a.state, &id)?.attachments.remove(&attachment);
                self.repository.save(a).await?;
                Ok(Reply::Done)
            }
            Operation::CreateUpload { id, input } => {
                editable(&mut a.state, &id)?;
                let _ = attachment_metadata(&input)?;
                let session = UploadSession {
                    id: Uuid::now_v7(),
                    expires_at: Utc::now() + Duration::hours(1),
                    next_offset: 0,
                    attachment: None,
                };
                a.state.uploads.insert(
                    session.id,
                    Upload {
                        session: session.clone(),
                        draft_id: id,
                        input,
                        bytes: Vec::new(),
                    },
                );
                self.repository.save(a).await?;
                Ok(Reply::Upload(session))
            }
            Operation::InspectUpload { id } => {
                let upload = a.state.uploads.get(&id).ok_or(Error::NotFound)?;
                if upload.session.expires_at <= Utc::now() {
                    return Err(Error::NotFound);
                }
                Ok(Reply::Upload(upload.session.clone()))
            }
            Operation::UploadRange {
                id,
                offset,
                total,
                bytes: data,
            } => {
                if total > u64::try_from(MAX_ATTACHMENT).map_err(|_| Error::Invalid)? {
                    return Err(Error::Invalid);
                }
                let upload = a.state.uploads.get_mut(&id).ok_or(Error::NotFound)?;
                if upload.session.expires_at <= Utc::now()
                    || offset > upload.session.next_offset
                    || offset.saturating_add(u64::try_from(data.len()).map_err(|_| Error::Invalid)?)
                        > total
                {
                    return Err(Error::Conflict);
                }
                let start = usize::try_from(offset).map_err(|_| Error::Invalid)?;
                if offset < upload.session.next_offset {
                    if upload.bytes.get(start..start + data.len()) != Some(data.as_slice()) {
                        return Err(Error::Conflict);
                    }
                } else {
                    upload.bytes.extend_from_slice(&data);
                    upload.session.next_offset =
                        u64::try_from(upload.bytes.len()).map_err(|_| Error::Invalid)?;
                }
                let complete = upload.session.next_offset == total;
                let draft_id = upload.draft_id.clone();
                let mut input = upload.input.clone();
                if complete {
                    input.data_base64 = STANDARD.encode(&upload.bytes);
                    upload.session.attachment = Some(attachment_metadata(&input)?);
                }
                let result = upload.session.clone();
                if complete {
                    editable(&mut a.state, &draft_id)?
                        .attachments
                        .insert(input.content_id.clone(), input);
                }
                self.repository.save(a).await?;
                Ok(Reply::Upload(result))
            }
            Operation::Submit { id } => self
                .submit_leased(a, &id, submission_deadline)
                .await
                .map(Reply::Submission),
        }
    }
}

/// What one operation produced, before the inbound port narrows it.
#[derive(strum::AsRefStr)]
#[expect(
    clippy::large_enum_variant,
    reason = "a reply lives only until its inbound port unwraps it"
)]
pub(crate) enum Reply {
    Folders(Vec<Folder>),
    Synced(folder_sync::PassOutcome),
    Changes(ChangePage),
    Message(Option<Message>),
    Messages(Vec<Message>),
    Bytes(Vec<u8>),
    Receipt(WriteReceipt),
    Draft(Draft),
    MaybeDraft(Option<Draft>),
    Drafts(Vec<Draft>),
    Attachments(Vec<DraftAttachment>),
    Attachment(DraftAttachment),
    Upload(UploadSession),
    Submission(SubmissionOutcome),
    Done,
}
impl Reply {
    /// Every operation has exactly one reply shape; anything else is a bug
    /// reported as a closed error rather than a panic.
    pub(crate) fn unexpected(self) -> Error {
        tracing::error!(
            reply = self.as_ref(),
            "IMAP operation produced an unexpected reply"
        );
        Error::Invalid
    }
}
fn editable<'a>(state: &'a mut AccountState, id: &MessageId) -> Result<&'a mut DraftState, Error> {
    let d = state.drafts.get_mut(id).ok_or(Error::NotFound)?;
    if !d.draft.is_draft || d.submission.is_some() {
        return Err(Error::Conflict);
    }
    Ok(d)
}
fn attachment_metadata(a: &AttachmentInput) -> Result<DraftAttachment, Error> {
    if a.name.len() > 1024
        || a.content_id.is_empty()
        || a.content_id.len() > 998
        || a.content_id.chars().any(char::is_control)
        || a.content_type.len() > 255
    {
        return Err(Error::Invalid);
    }
    let bytes = STANDARD
        .decode(&a.data_base64)
        .map_err(|_| Error::Invalid)?;
    if bytes.len() > MAX_ATTACHMENT {
        return Err(Error::Invalid);
    }
    Ok(DraftAttachment {
        id: a.content_id.clone(),
        name: a.name.clone(),
        size: u64::try_from(bytes.len()).map_err(|_| Error::Invalid)?,
        content_id: Some(a.content_id.clone()),
        inline: a.inline,
    })
}
fn models_attachment(
    a: &AttachmentInput,
    data: Vec<u8>,
) -> email_types::service::attachment::AttachmentToSend {
    email_types::service::attachment::AttachmentToSend {
        file_name: a.name.clone(),
        content_type: a.content_type.clone(),
        content_id: Some(a.content_id.clone()),
        is_inline: a.inline,
        data,
    }
}
fn new_draft(state: &AccountState, id: MessageId, input: DraftInput) -> Result<DraftState, Error> {
    let _: SendRequest =
        serde_json::from_value(input.content.clone()).map_err(|_| Error::Invalid)?;
    let conversation = input
        .reply_to
        .as_ref()
        .and_then(|p| state.messages.get(p))
        .map(|m| m.thread_id.clone())
        .map_or_else(|| ThreadId::new(format!("t:{}", input.correlation)), Ok)?;
    let mut content = input.content.clone();
    if let Some(message) = content.get_mut("message").and_then(Value::as_object_mut) {
        message.remove("attachments");
    }
    let fingerprint = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&content).map_err(|_| Error::Invalid)?)
    );
    Ok(DraftState {
        draft: Draft {
            id,
            conversation_id: conversation,
            version: Uuid::now_v7().to_string(),
            is_draft: true,
            app_revision: input.revision,
            content_fingerprint: fingerprint,
        },
        input,
        attachments: BTreeMap::new(),
        submission: None,
        sent_copy_pending: false,
        sent_copy_attempted: false,
        sent_projection_pending: false,
        frozen_content: None,
        answered_pending: false,
    })
}

mod actor;
mod admission;
pub mod folder_sync;
mod inbound;
mod organization;
mod scheduler;
mod send;
mod sync;
pub mod verification;
use sync::changes;
pub use verification::VerificationScopeKey;

/// The in-memory engine fakes, shared with imap_engine_outbound's tests.
#[cfg(any(test, feature = "test-utils"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
#[doc(hidden)]
pub mod test;
