use super::*;

#[derive(Default)]
pub(crate) struct RenewalControl {
    pub(crate) blocked: std::sync::Mutex<Option<Arc<tokio::sync::Semaphore>>>,
    pub(crate) failures: std::sync::atomic::AtomicU32,
    pub(crate) calls: std::sync::atomic::AtomicU32,
    pub(crate) attempted: tokio::sync::Notify,
}

pub(crate) struct MemoryRepository {
    pub(crate) fingerprint_calls: std::sync::Mutex<Vec<usize>>,
    pub(crate) fingerprint_failure: std::sync::atomic::AtomicBool,
    pub(crate) renewal: RenewalControl,
    pub(crate) revision: std::sync::atomic::AtomicI64,
    pub(crate) scoped_acquire_errors: std::sync::atomic::AtomicU32,
    pub(crate) owner_claims: std::sync::atomic::AtomicU32,
    pub(crate) owner_gate: std::sync::Mutex<Option<Arc<tokio::sync::Semaphore>>>,
    pub(crate) owner_errors: std::sync::atomic::AtomicU32,
    pub(crate) releases: std::sync::atomic::AtomicU32,
    pub(crate) acquire_gate: Option<Arc<tokio::sync::Semaphore>>,
    /// Saves that carry an accepted submission's Sent projection fail.
    pub(crate) fail_projected_saves: std::sync::atomic::AtomicBool,
    pub(crate) command_leases: Option<std::sync::Mutex<std::collections::HashSet<Uuid>>>,
    pub(crate) owner_available: std::sync::atomic::AtomicBool,
    pub(crate) state: std::sync::Mutex<AccountState>,
    pub(crate) saved_unknown: std::sync::atomic::AtomicBool,
    /// Unreadable locations by (folder, UIDVALIDITY, UID).
    pub(crate) unreadable: std::sync::Mutex<BTreeMap<(FolderId, u32, u32), UnreadableReason>>,
    /// Rows returned by the largest single range read.
    pub(crate) largest_range: std::sync::atomic::AtomicUsize,
    /// Locations whose flags a reply left stale, by (folder, UIDVALIDITY, UID).
    pub(crate) stale: std::sync::Mutex<BTreeSet<(FolderId, u32, u32)>>,
    /// Health saves that a concurrent preference write fences.
    pub(crate) fenced_health_saves: std::sync::atomic::AtomicU32,
    /// Verification admissions, as (attempt scopes, failure scopes).
    pub(crate) admissions: std::sync::Mutex<Vec<VerificationScopes>>,
    /// Failure scopes counted for rejected logins.
    pub(crate) verification_failures: std::sync::Mutex<Vec<Vec<(String, i32)>>>,
}
pub(crate) type VerificationScopes = (Vec<(String, i32)>, Vec<(String, i32)>);
impl Default for MemoryRepository {
    fn default() -> Self {
        Self {
            fingerprint_calls: Default::default(),
            fingerprint_failure: Default::default(),
            renewal: Default::default(),
            revision: Default::default(),
            scoped_acquire_errors: Default::default(),
            owner_claims: Default::default(),
            owner_gate: Default::default(),
            owner_errors: Default::default(),
            releases: Default::default(),
            acquire_gate: None,
            fail_projected_saves: Default::default(),
            command_leases: None,
            owner_available: AtomicBool::new(true),
            state: Default::default(),
            saved_unknown: AtomicBool::new(false),
            unreadable: Default::default(),
            largest_range: Default::default(),
            stale: Default::default(),
            fenced_health_saves: Default::default(),
            admissions: Default::default(),
            verification_failures: Default::default(),
        }
    }
}
impl MemoryRepository {
    fn view(&self, binding: Binding, lease_id: Option<Uuid>) -> Account {
        Account {
            binding,
            user_id: "owner".into(),
            ciphertext: Vec::new(),
            state: self.state.lock().unwrap().clone(),
            checkpoint: Default::default(),
            revision: self.revision.load(Ordering::Acquire),
            folder_preferences_revision: 0,
            loaded_for_sync: false,
            lease_id,
        }
    }
}
#[async_trait::async_trait]
impl Repository for MemoryRepository {
    async fn idle_state(
        &self,
        _: &str,
    ) -> Result<Option<crate::domain::adaptive_idle::IdleState>, Error> {
        Ok(None)
    }
    async fn save_idle_state(
        &self,
        _: &str,
        _: &crate::domain::adaptive_idle::IdleState,
    ) -> Result<(), Error> {
        Ok(())
    }
    async fn claim_owner(&self, _: Binding, _: Uuid) -> Result<bool, Error> {
        self.owner_claims.fetch_add(1, Ordering::Relaxed);
        let gate = self.owner_gate.lock().unwrap().clone();
        if let Some(gate) = gate {
            gate.acquire()
                .await
                .map_err(|_| Error::ConnectionUnavailable)?
                .forget();
        }
        if self
            .owner_errors
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
            .is_ok()
        {
            return Err(Error::ConnectionUnavailable);
        }
        Ok(self.owner_available.load(Ordering::Acquire))
    }
    async fn holds_owner(&self, _: Binding, _: Uuid) -> Result<bool, Error> {
        Ok(self.owner_available.load(Ordering::Acquire))
    }
    async fn release_owner(&self, _: Binding, _: Uuid) -> Result<(), Error> {
        Ok(())
    }
    async fn admit_verification(
        &self,
        attempts: &[(String, i32)],
        failures: &[(String, i32)],
    ) -> Result<(), Error> {
        self.admissions
            .lock()
            .unwrap()
            .push((attempts.to_vec(), failures.to_vec()));
        Ok(())
    }
    async fn record_verification_failure(&self, failures: &[(String, i32)]) -> Result<(), Error> {
        self.verification_failures
            .lock()
            .unwrap()
            .push(failures.to_vec());
        Ok(())
    }
    async fn put_verification(&self, _: VerifiedAccount) -> Result<(), Error> {
        Err(Error::Invalid)
    }
    async fn verification(&self, _: Uuid) -> Result<VerifiedAccount, Error> {
        Err(Error::NotFound)
    }
    async fn connect(&self, _: Binding, _: &str, _: Option<Vec<u8>>, _: Uuid) -> Result<(), Error> {
        Err(Error::Invalid)
    }
    async fn credentials(&self, _: Binding) -> Result<(String, Vec<u8>), Error> {
        Ok(("owner".into(), Vec::new()))
    }
    async fn acquire(&self, binding: Binding) -> Result<Account, Error> {
        if let Some(gate) = &self.acquire_gate {
            gate.acquire()
                .await
                .map_err(|_| Error::ConnectionUnavailable)?
                .forget();
        }
        if let Some(leases) = &self.command_leases
            && !leases.lock().unwrap().insert(binding.link_id)
        {
            return Err(Error::AccountBusy);
        }
        Ok(self.view(binding, Some(Uuid::now_v7())))
    }

    async fn acquire_scoped(
        &self,
        binding: Binding,
        selection: StateSelection,
    ) -> Result<Account, Error> {
        if self
            .scoped_acquire_errors
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1))
            .is_ok()
        {
            return Err(Error::AccountBusy);
        }
        let mut account = self.acquire(binding).await?;
        account.loaded_for_sync = matches!(selection, StateSelection::Sync);
        Ok(account)
    }
    async fn frozen_submission(
        &self,
        _: &Account,
        draft_id: &MessageId,
    ) -> Result<Option<serde_json::Value>, Error> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .drafts
            .get(draft_id)
            .and_then(|draft| draft.frozen_content.clone()))
    }

    async fn read_scoped(&self, binding: Binding, _: StateSelection) -> Result<Account, Error> {
        let mut account = if self.command_leases.is_some() {
            self.view(binding, None)
        } else {
            self.acquire(binding).await?
        };
        account.lease_id = None;
        Ok(account)
    }
    async fn validate_read(&self, _: &Account) -> Result<(), Error> {
        if !self.owner_available.load(Ordering::Acquire) {
            return Err(Error::Conflict);
        }
        let state = self.state.lock().unwrap();
        if let Some(error) = state.credential_issue() {
            return Err(error);
        }
        Ok(())
    }
    async fn save_health(&self, account: &mut Account) -> Result<(), Error> {
        account.lease_id.ok_or(Error::Conflict)?;
        if self
            .fenced_health_saves
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
            .is_ok()
        {
            return Err(Error::Conflict);
        }
        let small = account.state.small_state();
        let mut state = self.state.lock().unwrap();
        let AccountState {
            needs_reauth,
            mailbox_issue,
            unreadable_messages,
            notification_pending,
            notification_pending_since,
            send_day,
            sends_today,
            send_penalty_until,
            sent_effects_cursor,
            ..
        } = small;
        state.needs_reauth = needs_reauth;
        state.mailbox_issue = mailbox_issue;
        state.unreadable_messages = unreadable_messages;
        state.notification_pending = notification_pending;
        state.notification_pending_since = notification_pending_since;
        state.send_day = send_day;
        state.sends_today = sends_today;
        state.send_penalty_until = send_penalty_until;
        state.sent_effects_cursor = sent_effects_cursor;
        account.revision = self.revision.fetch_add(1, Ordering::AcqRel) + 1;
        Ok(())
    }

    async fn save(&self, account: &mut Account) -> Result<(), Error> {
        account.lease_id.ok_or(Error::Conflict)?;
        if self.fail_projected_saves.load(Ordering::Acquire)
            && account.state.drafts.values().any(|d| {
                d.submission == Some(SubmissionOutcome::Accepted) && !d.sent_projection_pending
            })
        {
            return Err(Error::ConnectionUnavailable);
        }
        if account
            .state
            .drafts
            .values()
            .any(|d| d.submission == Some(SubmissionOutcome::Unknown))
        {
            self.saved_unknown.store(true, Ordering::Release);
        }
        let mut state = self.state.lock().unwrap();
        if account.loaded_for_sync {
            // A sync account writes mailbox rows through FolderIndex; its own save
            // carries only draft and account changes, like the Postgres row diff.
            state.drafts = account.state.drafts.clone();
            state.sent_effects_cursor = account.state.sent_effects_cursor.clone();
            state.notification_pending = account.state.notification_pending;
            state.notification_pending_since = account.state.notification_pending_since;
        } else {
            *state = account.state.clone();
        }
        account.revision = self.revision.fetch_add(1, Ordering::AcqRel) + 1;
        Ok(())
    }
    async fn renew(&self, account: &Account) -> Result<(), Error> {
        account.lease_id.ok_or(Error::Conflict)?;
        self.renewal.calls.fetch_add(1, Ordering::AcqRel);
        self.renewal.attempted.notify_one();
        let blocked = self.renewal.blocked.lock().unwrap().clone();
        if let Some(blocked) = blocked {
            blocked
                .acquire()
                .await
                .map_err(|_| Error::ConnectionUnavailable)?
                .forget();
        }
        let failed = self
            .renewal
            .failures
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1))
            .is_ok();
        if failed {
            Err(Error::ConnectionUnavailable)
        } else {
            Ok(())
        }
    }
    async fn release(&self, account: &Account) -> Result<(), Error> {
        account.lease_id.ok_or(Error::Conflict)?;
        self.releases.fetch_add(1, Ordering::Relaxed);
        if let Some(leases) = &self.command_leases {
            assert!(leases.lock().unwrap().remove(&account.binding.link_id));
        }
        Ok(())
    }
    async fn delete(&self, _: Binding) -> Result<(), Error> {
        Ok(())
    }
    async fn bindings(&self, _: i64, _: &[Uuid]) -> Result<Vec<Binding>, Error> {
        Ok(Vec::new())
    }
}
pub(crate) struct TestCipher;
#[async_trait::async_trait]
impl CredentialCipher for TestCipher {
    async fn encrypt(&self, _: Uuid, _: &str, _: &Credentials) -> Result<Vec<u8>, Error> {
        Ok(Vec::new())
    }
    async fn decrypt(&self, _id: Uuid, _: &str, _: &[u8]) -> Result<Credentials, Error> {
        Ok(Credentials {
            features: None,
            binding: Some(Binding {
                link_id: _id,
                sync_generation: SyncGeneration::new(1),
                grant_generation: GrantGeneration::new(1),
            }),
            user_id: "owner".into(),
            email: "owner@example.net".into(),
            imap: Login {
                endpoint: Endpoint {
                    host: "imap.example.net".into(),
                    port: 993,
                    tls: TlsMode::Implicit,
                    username: "owner@example.net".into(),
                },
                password: Secret("sentinel-password".into()),
            },
            smtp: Login {
                endpoint: Endpoint {
                    host: "smtp.example.net".into(),
                    port: 465,
                    tls: TlsMode::Implicit,
                    username: "owner@example.net".into(),
                },
                password: Secret("sentinel-password".into()),
            },
        })
    }
}
pub(crate) struct OrganizationWorkControl {
    pub(crate) reads: std::sync::atomic::AtomicU32,
    pub(crate) writes: std::sync::atomic::AtomicU32,
    pub(crate) seen: AtomicBool,
    pub(crate) busy_after_write: AtomicBool,
}

pub(crate) struct IdleWorkControl {
    pub(crate) entries: std::sync::atomic::AtomicU32,
    pub(crate) started: tokio::sync::Notify,
    pub(crate) released: tokio::sync::Semaphore,
    pub(crate) outcome: WaitOutcome,
}

pub(crate) struct ProviderWorkControl {
    pub(crate) idle: Option<Arc<IdleWorkControl>>,
    pub(crate) failures: BTreeMap<u32, Error>,
    pub(crate) organization: Option<Arc<OrganizationWorkControl>>,
    pub(crate) source: Option<Vec<u8>>,
    pub(crate) started: tokio::sync::mpsc::UnboundedSender<Uuid>,
    pub(crate) released: tokio::sync::Semaphore,
}
impl ProviderWorkControl {
    async fn wait(&self, credentials: &Credentials) -> Result<(), Error> {
        let binding = credentials.binding.ok_or(Error::Invalid)?;
        self.started
            .send(binding.link_id)
            .map_err(|_| Error::ConnectionUnavailable)?;
        self.released
            .acquire()
            .await
            .map_err(|_| Error::ConnectionUnavailable)?
            .forget();
        Ok(())
    }
}

pub(crate) struct UncertainTransport {
    pub(crate) repository: Arc<MemoryRepository>,
    pub(crate) submissions: std::sync::atomic::AtomicU32,
    pub(crate) deadline: AtomicBool,
    pub(crate) submission_deadline: std::sync::Mutex<Option<tokio::time::Instant>>,
    pub(crate) refusal: Option<SubmissionRefusal>,
    pub(crate) sent_found: std::sync::Mutex<std::collections::BTreeSet<String>>,
    pub(crate) provider_work: Option<Arc<ProviderWorkControl>>,
    pub(crate) submit_control: Option<Arc<ProviderWorkControl>>,
    /// Terminating dots the transport sent, after the fence allowed them.
    pub(crate) terminators: std::sync::atomic::AtomicU32,
    /// Answer the terminator with 250.
    pub(crate) accept: AtomicBool,
    /// Holds the submission after its body, before the terminator fence.
    pub(crate) body_control: Option<Arc<ProviderWorkControl>>,
    /// What an APPEND-capable Sent reconciliation does.
    pub(crate) append: std::sync::Mutex<AppendScript>,
}

/// Scripted APPEND behavior for Sent-copy reconciliation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum AppendScript {
    /// Open the gate, then lose the connection: the copy is unresolved.
    #[default]
    Uncertain,
    /// Fail at login, before the gate.
    FailBeforeGate,
    /// Open the gate; the server answers APPEND with a tagged NO.
    Refused,
    /// Open the gate and store the copy.
    Stored,
    /// Open the gate; the connection fails before any APPEND byte is written.
    NotSent,
}
#[async_trait::async_trait]
impl MailTransport for UncertainTransport {
    async fn maintenance(&self) {}

    async fn verify_features(
        &self,
        credentials: &Credentials,
    ) -> Result<Option<crate::domain::server_features::ServerFeatures>, Error> {
        self.verify(credentials).await?;
        Ok(None)
    }

    async fn wait_folder(
        &self,
        _: &Credentials,
        _: &FolderState,
        _: u64,
    ) -> Result<WaitOutcome, Error> {
        Ok(WaitOutcome::Changed)
    }
    async fn message(
        &self,
        _: &Credentials,
        _: &str,
        _: UidValidity,
        uid: Uid,
    ) -> Result<Option<RemoteMessage>, Error> {
        let uid = uid.get();
        if let Some(control) = &self.provider_work
            && let Some(organization) = &control.organization
        {
            if organization.writes.load(Ordering::SeqCst) > 0
                && organization.busy_after_write.swap(false, Ordering::SeqCst)
            {
                return Err(Error::AccountBusy);
            }
            organization.reads.fetch_add(1, Ordering::SeqCst);
            let state = self.repository.state.lock().unwrap();
            let Some(message) = state.messages.values().next() else {
                return Ok(None);
            };
            return Ok(Some(RemoteMessage {
                gmail_labels: None,
                uid: Uid::new(uid).unwrap(),
                flags: if organization.seen.load(Ordering::SeqCst) {
                    vec!["\\Seen".into()]
                } else {
                    Vec::new()
                },
                mime: Arc::from(STANDARD.decode(&message.mime_base64).unwrap()),
                size: message.size,
                received_at: message.received_at,
                modseq: None,
                gmail_message_id: None,
                native_message_id: None,
                native_thread_id: None,
            }));
        }
        Ok(None)
    }
    async fn disconnect(&self, _: Binding) -> Result<(), Error> {
        Ok(())
    }
    async fn source(
        &self,
        credentials: &Credentials,
        _: &str,
        _: UidValidity,
        uid: Uid,
    ) -> Result<Vec<u8>, Error> {
        let uid = uid.get();
        if let Some(control) = &self.provider_work {
            control.wait(credentials).await?;
            if let Some(error) = control.failures.get(&uid) {
                return Err(*error);
            }
            if let Some(source) = &control.source {
                return Ok(source.clone());
            }
        }
        Err(Error::NotFound)
    }
    async fn wait_change(
        &self,
        _: &Credentials,
        _: &[FolderState],
        _: u64,
    ) -> Result<WaitOutcome, Error> {
        if let Some(control) = &self.provider_work {
            if let Some(idle) = &control.idle {
                idle.entries.fetch_add(1, Ordering::Relaxed);
                idle.started.notify_one();
                idle.released
                    .acquire()
                    .await
                    .map_err(|_| Error::ConnectionUnavailable)?
                    .forget();
                return Ok(idle.outcome);
            }
            return std::future::pending().await;
        }
        Ok(WaitOutcome::Changed)
    }
    async fn verify(&self, _: &Credentials) -> Result<(), Error> {
        Ok(())
    }
    async fn open_folders(
        &self,
        credentials: &Credentials,
    ) -> Result<Box<dyn FolderReader>, Error> {
        if let Some(control) = &self.provider_work {
            control.wait(credentials).await?;
            if let Some(error) = control.failures.get(&0) {
                return Err(*error);
            }
        }
        Ok(Box::new(EmptyReader))
    }
    async fn apply(
        &self,
        _: &Credentials,
        _: &str,
        _: UidValidity,
        _: Uid,
        action: RemoteAction,
    ) -> Result<RemoteWriteReceipt, ApplyError> {
        if let Some(control) = &self.provider_work
            && let Some(organization) = &control.organization
        {
            organization.writes.fetch_add(1, Ordering::SeqCst);
            let RemoteAction::Flag { flag, enabled } = action else {
                panic!("expected organization flag fixture");
            };
            assert_eq!(flag, "\\Seen");
            organization.seen.store(enabled, Ordering::SeqCst);
        }
        Ok(RemoteWriteReceipt::default())
    }
    async fn submit(
        &self,
        credentials: &Credentials,
        _: &str,
        _: &[String],
        _: &[u8],
        pre_body_deadline: tokio::time::Instant,
        fence: &mut dyn SubmissionFence,
    ) -> Result<TransportSubmission, Error> {
        *self.submission_deadline.lock().unwrap() = Some(pre_body_deadline);
        self.submissions.fetch_add(1, Ordering::AcqRel);
        if let Some(refusal) = self.refusal {
            return Ok(TransportSubmission {
                outcome: SubmissionOutcome::Rejected { refusal },
                deadline_exceeded: false,
            });
        }
        // The envelope and body are in flight; nothing is terminated yet.
        if let Some(control) = &self.body_control {
            control.wait(credentials).await?;
        }
        fence.before_terminator().await?;
        assert!(self.repository.saved_unknown.load(Ordering::Acquire));
        self.terminators.fetch_add(1, Ordering::AcqRel);
        // The terminator has left; wait for the final reply.
        if let Some(control) = &self.submit_control {
            match tokio::time::timeout_at(
                pre_body_deadline + SUBMISSION_DATA_BUDGET,
                control.wait(credentials),
            )
            .await
            {
                Ok(result) => result?,
                Err(_) => {
                    return Ok(TransportSubmission {
                        outcome: SubmissionOutcome::Unknown,
                        deadline_exceeded: true,
                    });
                }
            }
            control
                .started
                .send(credentials.binding.ok_or(Error::Invalid)?.link_id)
                .map_err(|_| Error::ConnectionUnavailable)?;
        }
        let accepted = self.accept.load(Ordering::Acquire);
        if accepted {
            fence.accepted().await;
            // The first write after 250 is the acceptance alone; the Sent
            // projection follows it.
            assert!(
                self.repository
                    .state
                    .lock()
                    .unwrap()
                    .drafts
                    .values()
                    .any(|d| d.submission == Some(SubmissionOutcome::Accepted)
                        && d.sent_projection_pending
                        && !d.draft.is_draft)
            );
        }
        Ok(TransportSubmission {
            outcome: if accepted {
                SubmissionOutcome::Accepted
            } else {
                SubmissionOutcome::Unknown
            },
            deadline_exceeded: self.deadline.load(Ordering::Acquire),
        })
    }
    async fn save_sent(
        &self,
        _: &Credentials,
        message_id: &str,
        _: &[u8],
        append: Option<&mut dyn AppendGate>,
    ) -> Result<SentCopy, Error> {
        if let Some(gate) = append {
            let script = *self.append.lock().unwrap();
            if script == AppendScript::FailBeforeGate {
                return Err(Error::ConnectionUnavailable);
            }
            gate.open().await?;
            match script {
                AppendScript::Refused => return Ok(SentCopy::AppendRefused),
                AppendScript::NotSent => return Ok(SentCopy::AppendNotSent),
                AppendScript::Stored => {
                    self.sent_found.lock().unwrap().insert(message_id.into());
                    return Ok(SentCopy::Copied);
                }
                AppendScript::Uncertain | AppendScript::FailBeforeGate => {}
            }
            assert!(
                self.repository
                    .state
                    .lock()
                    .unwrap()
                    .drafts
                    .values()
                    .all(|d| d.sent_copy_attempted)
            );
            self.submissions.fetch_add(1, Ordering::AcqRel);
            Err(Error::ConnectionUnavailable)
        } else {
            Ok(if self.sent_found.lock().unwrap().contains(message_id) {
                SentCopy::Copied
            } else {
                SentCopy::NotFound
            })
        }
    }
}

#[derive(Default)]
pub(crate) struct RecordingNotifier(
    pub(crate) std::sync::Mutex<Vec<Notification>>,
    pub(crate) std::sync::atomic::AtomicU32,
);
#[async_trait::async_trait]
impl Notifier for RecordingNotifier {
    async fn notify(&self, notification: Notification) -> Result<(), Error> {
        if self
            .1
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1))
            .is_ok()
        {
            return Err(Error::ConnectionUnavailable);
        }
        self.0.lock().unwrap().push(notification);
        Ok(())
    }
}

impl MemoryRepository {
    pub(crate) fn largest_range_read(&self) -> usize {
        self.largest_range.load(Ordering::Acquire)
    }
    fn live(&self, key: &FolderKey) -> Vec<crate::domain::sync_core::StoredRow> {
        let state = self.state.lock().unwrap();
        let stale = self.stale.lock().unwrap();
        let mut rows = state
            .locations
            .iter()
            .filter(|l| {
                l.folder_id == key.folder_id
                    && l.uid_validity == Some(key.uid_validity)
                    && l.uid.is_some()
                    && l.vanished_at.is_none()
            })
            .map(|l| crate::domain::sync_core::StoredRow {
                uid: l.uid.expect("a live location has a UID"),
                message_id: Some(l.message_id.clone()),
                flags: l.flags.clone(),
                modseq: l.modseq,
                labels: l.gmail_labels.clone(),
                needs_refresh: stale.contains(&(
                    l.folder_id.clone(),
                    l.uid_validity.map_or(0, UidValidity::get),
                    l.uid.map_or(0, Uid::get),
                )),
            })
            .collect::<Vec<_>>();
        rows.extend(
            self.unreadable
                .lock()
                .unwrap()
                .keys()
                .filter(|(folder, epoch, _)| {
                    *folder == key.folder_id && *epoch == key.uid_validity.get()
                })
                .map(|(_, _, uid)| crate::domain::sync_core::StoredRow {
                    uid: Uid::new(*uid).unwrap(),
                    message_id: None,
                    flags: Vec::new(),
                    modseq: None,
                    labels: None,
                    needs_refresh: false,
                }),
        );
        rows.sort_by_key(|r| r.uid);
        rows
    }
    /// The folder state epoch maintenance compares rows with; 0 means not yet known.
    fn current_epoch(state: &AccountState, folder_id: &str) -> Option<u32> {
        state
            .folders
            .get(folder_id)
            .map(|f| f.uid_validity.map_or(0, UidValidity::get))
    }
    /// Mirror `write_health`: page writes persist account health and wake intent.
    fn write_health(&self, account: &mut Account) {
        let small = account.state.small_state();
        let mut state = self.state.lock().unwrap();
        state.notification_pending = small.notification_pending;
        state.notification_pending_since = small.notification_pending_since;
        state.unreadable_messages = small.unreadable_messages;
        state.mailbox_issue = small.mailbox_issue;
        account.revision = self.revision.fetch_add(1, Ordering::AcqRel) + 1;
    }
}

fn same(location: &Location, locator: &crate::domain::sync_core::identity::Locator) -> bool {
    location.folder_id == locator.folder_id
        && location.uid_validity == locator.uid_validity
        && location.uid == locator.uid
}

#[async_trait::async_trait]
impl FolderIndex for MemoryRepository {
    async fn window_end(
        &self,
        _: &Account,
        key: &FolderKey,
        after: u32,
        rows: u32,
    ) -> Result<Option<Uid>, Error> {
        Ok(self
            .live(key)
            .into_iter()
            .filter(|r| r.message_id.is_some() && r.uid.get() > after)
            .nth(usize::try_from(rows.saturating_sub(1)).unwrap())
            .map(|r| r.uid))
    }
    async fn read_range(
        &self,
        _: &Account,
        key: &FolderKey,
        range: crate::domain::sync_core::UidRange,
    ) -> Result<Vec<crate::domain::sync_core::StoredRow>, Error> {
        let rows = self
            .live(key)
            .into_iter()
            .filter(|r| range.contains(r.uid))
            .collect::<Vec<_>>();
        self.largest_range.fetch_max(rows.len(), Ordering::AcqRel);
        Ok(rows)
    }
    async fn read_uids(
        &self,
        _: &Account,
        key: &FolderKey,
        uids: &[Uid],
    ) -> Result<Vec<crate::domain::sync_core::StoredRow>, Error> {
        Ok(self
            .live(key)
            .into_iter()
            .filter(|r| uids.contains(&r.uid))
            .collect())
    }
    async fn read_locations(
        &self,
        _: &Account,
        key: &FolderKey,
        after: u32,
        limit: u32,
    ) -> Result<Vec<Location>, Error> {
        let mut rows = self
            .state
            .lock()
            .unwrap()
            .locations
            .iter()
            .filter(|l| {
                l.folder_id == key.folder_id
                    && l.uid_validity == Some(key.uid_validity)
                    && l.uid.is_some_and(|uid| uid.get() > after)
                    && l.vanished_at.is_none()
            })
            .cloned()
            .collect::<Vec<_>>();
        rows.sort_by_key(|l| l.uid);
        rows.truncate(usize::try_from(limit).unwrap());
        Ok(rows)
    }
    async fn read_repairs(
        &self,
        _: &Account,
        key: &FolderKey,
        after: u32,
        limit: u32,
        include_unreadable: bool,
    ) -> Result<Vec<RepairRow>, Error> {
        let mut rows = self
            .unreadable
            .lock()
            .unwrap()
            .iter()
            .filter(|((folder, epoch, uid), reason)| {
                *folder == key.folder_id
                    && *epoch == key.uid_validity.get()
                    && *uid > after
                    && (include_unreadable || **reason == UnreadableReason::Pending)
            })
            .map(|((_, _, uid), reason)| RepairRow {
                uid: Uid::new(*uid).unwrap(),
                reason: Some(*reason),
            })
            .collect::<Vec<_>>();
        rows.extend(
            self.stale
                .lock()
                .unwrap()
                .iter()
                .filter(|(folder, epoch, uid)| {
                    *folder == key.folder_id && *epoch == key.uid_validity.get() && *uid > after
                })
                .map(|(_, _, uid)| RepairRow {
                    uid: Uid::new(*uid).unwrap(),
                    reason: None,
                }),
        );
        rows.sort_by_key(|row| row.uid);
        rows.truncate(usize::try_from(limit).unwrap());
        Ok(rows)
    }
    async fn owed_repairs(&self, _: &Account, key: &FolderKey) -> Result<OwedRepairs, Error> {
        let unreadable = self.unreadable.lock().unwrap();
        let mine = |folder: &FolderId, epoch: &u32| {
            *folder == key.folder_id && *epoch == key.uid_validity.get()
        };
        Ok(OwedRepairs {
            soon: unreadable.iter().any(|((folder, epoch, _), reason)| {
                mine(folder, epoch) && *reason == UnreadableReason::Pending
            }) || self
                .stale
                .lock()
                .unwrap()
                .iter()
                .any(|(folder, epoch, _)| mine(folder, epoch)),
            unreadable: unreadable.iter().any(|((folder, epoch, _), reason)| {
                mine(folder, epoch) && *reason != UnreadableReason::Pending
            }),
        })
    }
    async fn locations_at(
        &self,
        _: &Account,
        folders: &[FolderId],
        uid_validity: UidValidity,
        uids: &[Uid],
    ) -> Result<Vec<Location>, Error> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .locations
            .iter()
            .filter(|l| {
                folders.contains(&l.folder_id)
                    && l.uid_validity == Some(uid_validity)
                    && l.uid.is_some_and(|uid| uids.contains(&uid))
                    && l.vanished_at.is_none()
            })
            .cloned()
            .collect())
    }
    async fn members(
        &self,
        _: &Account,
        key: &FolderKey,
        ids: &[MessageId],
        excluding: &[Uid],
    ) -> Result<BTreeSet<MessageId>, Error> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .locations
            .iter()
            .filter(|l| {
                l.folder_id == key.folder_id
                    && l.uid_validity == Some(key.uid_validity)
                    && l.uid.is_some()
                    && l.vanished_at.is_none()
                    && ids.contains(&l.message_id)
                    && !l.uid.is_some_and(|uid| excluding.contains(&uid))
            })
            .map(|l| l.message_id.clone())
            .collect())
    }
    async fn live_messages(
        &self,
        _: &Account,
        ids: &[MessageId],
        excluding: &[crate::domain::sync_core::identity::Locator],
    ) -> Result<BTreeSet<MessageId>, Error> {
        let state = self.state.lock().unwrap();
        Ok(state
            .locations
            .iter()
            .filter(|l| {
                l.uid.is_some()
                    && l.vanished_at.is_none()
                    && ids.contains(&l.message_id)
                    && Self::current_epoch(&state, l.folder_id.as_str()).is_some_and(|epoch| {
                        epoch == 0 || epoch == l.uid_validity.map_or(0, UidValidity::get)
                    })
                    && !excluding.iter().any(|locator| same(l, locator))
            })
            .map(|l| l.message_id.clone())
            .collect())
    }
    async fn locations_of(&self, _: &Account, ids: &[MessageId]) -> Result<Vec<Location>, Error> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .locations
            .iter()
            .filter(|l| ids.contains(&l.message_id) && l.uid.is_some())
            .cloned()
            .collect())
    }
    async fn canonical_locations(
        &self,
        _: &Account,
        ids: &[MessageId],
        excluding: &[crate::domain::sync_core::identity::Locator],
        skip_folders: &[FolderId],
    ) -> Result<BTreeMap<MessageId, Location>, Error> {
        let state = self.state.lock().unwrap();
        let mut found = state
            .locations
            .iter()
            .filter(|l| {
                l.uid.is_some()
                    && l.vanished_at.is_none()
                    && ids.contains(&l.message_id)
                    && !skip_folders.contains(&l.folder_id)
                    && Self::current_epoch(&state, l.folder_id.as_str()).is_some_and(|epoch| {
                        epoch == 0 || epoch == l.uid_validity.map_or(0, UidValidity::get)
                    })
                    && !excluding.iter().any(|locator| same(l, locator))
            })
            .cloned()
            .collect::<Vec<_>>();
        found.sort_by(|a, b| (&a.folder_id, a.uid).cmp(&(&b.folder_id, b.uid)));
        let mut chosen = BTreeMap::new();
        for location in found {
            chosen
                .entry(location.message_id.clone())
                .or_insert(location);
        }
        Ok(chosen)
    }
    async fn reserved_elsewhere(
        &self,
        _: &Account,
        ids: &[MessageId],
        destination: &str,
        now: DateTime<Utc>,
    ) -> Result<BTreeSet<MessageId>, Error> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .locations
            .iter()
            .filter(|l| {
                l.uid.is_none()
                    && ids.contains(&l.message_id)
                    && l.folder_id != FolderId::from(destination)
                    && l.fresh_since.is_some_and(|reserved| {
                        reserved > now - crate::domain::sync_core::MOVE_RESERVATION_TTL
                    })
            })
            .map(|l| l.message_id.clone())
            .collect())
    }
    async fn candidates(
        &self,
        account: &Account,
        fingerprints: &[MessageFingerprint],
        destination: Option<&str>,
        now: DateTime<Utc>,
    ) -> Result<Vec<Location>, Error> {
        account.lease_id.ok_or(Error::Conflict)?;
        self.fingerprint_calls
            .lock()
            .unwrap()
            .push(fingerprints.len());
        if self.fingerprint_failure.load(Ordering::Acquire) {
            return Err(Error::ConnectionUnavailable);
        }
        let state = self.state.lock().unwrap();
        Ok(state
            .locations
            .iter()
            .filter(|l| fingerprints.contains(&l.fingerprint))
            .filter(|l| {
                if l.uid.is_none() {
                    // A reservation for the destination, matchable until it expires.
                    return destination == Some(l.folder_id.as_str())
                        && l.fresh_since.is_some_and(|reserved| {
                            reserved > now - crate::domain::sync_core::MOVE_RESERVATION_TTL
                        });
                }
                l.vanished_at.is_some()
                    || l.fresh_since.is_some()
                    || Self::current_epoch(&state, l.folder_id.as_str()).is_none_or(|epoch| {
                        epoch != 0 && epoch != l.uid_validity.map_or(0, UidValidity::get)
                    })
            })
            .cloned()
            .collect())
    }
    async fn messages(&self, _: &Account, ids: &[MessageId]) -> Result<Vec<Message>, Error> {
        let state = self.state.lock().unwrap();
        // Metadata only, as the Postgres index reads it.
        Ok(ids
            .iter()
            .filter_map(|id| state.messages.get(id).cloned())
            .map(|mut message| {
                if !message.source_complete {
                    message.mime_base64.clear();
                }
                message
            })
            .collect())
    }
    async fn thread_refs(
        &self,
        _: &Account,
        references: &[String],
    ) -> Result<BTreeMap<String, ThreadId>, Error> {
        let state = self.state.lock().unwrap();
        Ok(references
            .iter()
            .filter_map(|r| state.thread_refs.get(r).map(|t| (r.clone(), t.clone())))
            .collect())
    }
    async fn sent_drafts(
        &self,
        _: &Account,
        message_ids: &[String],
    ) -> Result<BTreeMap<String, (MessageId, DraftState)>, Error> {
        let state = self.state.lock().unwrap();
        let mut found = BTreeMap::new();
        for (id, draft) in &state.drafts {
            let message_id = draft
                .frozen_content
                .as_ref()
                .unwrap_or(&draft.input.content)
                .get("message_id")
                .and_then(serde_json::Value::as_str)
                .map(|value| value.trim_matches(['<', '>']).to_owned());
            if let Some(message_id) = message_id.filter(|value| message_ids.contains(value)) {
                let mut projected = draft.clone();
                projected.frozen_content = None;
                projected.input.content =
                    serde_json::json!({"message_id": draft.input.content.get("message_id")});
                found.insert(message_id, (id.clone(), projected));
            }
        }
        Ok(found)
    }
    async fn apply(
        &self,
        account: &mut Account,
        commit: PageCommit,
        now: DateTime<Utc>,
    ) -> Result<(), Error> {
        account.lease_id.ok_or(Error::Conflict)?;
        {
            let mut state = self.state.lock().unwrap();
            for folder in commit.folders {
                let entry = state
                    .folders
                    .entry(folder.folder.id.clone())
                    .or_insert_with(|| folder.clone());
                let journal = entry.journal.clone();
                // Counters belong to an incarnation: a new epoch clears them.
                let counters = if entry.uid_validity == folder.uid_validity {
                    (
                        entry.uid_next,
                        entry.messages,
                        entry.highest_modseq,
                        entry.last_full_sync,
                        entry.full_sync_due,
                    )
                } else {
                    (None, None, None, None, None)
                };
                *entry = folder.clone();
                (
                    entry.uid_next,
                    entry.messages,
                    entry.highest_modseq,
                    entry.last_full_sync,
                    entry.full_sync_due,
                ) = counters;
                let mut merged = journal;
                for change in folder.journal {
                    if !merged.contains(&change) {
                        merged.push(change);
                    }
                }
                if let Some(oldest) = entry.sequence.checked_sub(JOURNAL_RETAINED) {
                    merged.retain(|change| change.sequence > oldest);
                }
                entry.journal = merged;
            }
            for (id, draft) in commit.drafts {
                if let Some(stored) = state.drafts.get_mut(&id) {
                    let content = stored.input.content.clone();
                    *stored = draft;
                    stored.input.content = content;
                }
            }
            for id in &commit.removed_messages {
                state.messages.remove(id);
            }
            for (id, mut message) in commit.messages {
                // A metadata-only write keeps the stored headers.
                if message.mime_base64.is_empty()
                    && let Some(stored) = state.messages.get(&id)
                {
                    message.mime_base64 = stored.mime_base64.clone();
                }
                state.messages.insert(id, message);
            }
            state.thread_refs.extend(commit.thread_refs);
            state
                .locations
                .retain(|l| !commit.removed_locations.iter().any(|r| same(l, r)));
            state.locations.retain(|l| {
                l.uid.is_some()
                    || !commit
                        .removed_reservations
                        .iter()
                        .any(|(folder, message)| *folder == l.folder_id && *message == l.message_id)
            });
            let mut unreadable = self.unreadable.lock().unwrap();
            let mut stale = self.stale.lock().unwrap();
            unreadable.retain(|(folder, epoch, uid), _| {
                !commit.removed_locations.iter().any(|r| {
                    r.folder_id == *folder
                        && r.uid_validity == UidValidity::new(*epoch)
                        && r.uid == Uid::new(*uid)
                }) && !commit.locations.contains_key(&(
                    folder.clone(),
                    UidValidity::new(*epoch),
                    Uid::new(*uid),
                ))
            });
            for (key, location) in commit.locations {
                stale.remove(&(
                    key.0.clone(),
                    key.1.map_or(0, UidValidity::get),
                    key.2.map_or(0, Uid::get),
                ));
                state.locations.retain(|l| {
                    !(l.folder_id == location.folder_id
                        && l.uid_validity == location.uid_validity
                        && l.uid == location.uid)
                });
                state.locations.push(location);
            }
            for (key, uid, reason) in commit.unreadable {
                unreadable.insert((key.folder_id, key.uid_validity.get(), uid.get()), reason);
            }
            for (key, uid) in commit.stale {
                stale.insert((key.folder_id, key.uid_validity.get(), uid.get()));
            }
            for vanished in &commit.vanished {
                for location in state.locations.iter_mut().filter(|l| same(l, vanished)) {
                    location.vanished_at = Some(now);
                    location.fresh_since = None;
                }
            }
        }
        self.write_health(account);
        Ok(())
    }
    async fn checkpoint(&self, account: &mut Account, folder: &FolderState) -> Result<(), Error> {
        account.lease_id.ok_or(Error::Conflict)?;
        {
            let mut state = self.state.lock().unwrap();
            let journal = state
                .folders
                .get(&folder.folder.id)
                .map(|f| f.journal.clone())
                .unwrap_or_default();
            let mut stored = folder.clone();
            stored.journal = journal;
            state.folders.insert(folder.folder.id.clone(), stored);
        }
        self.write_health(account);
        Ok(())
    }
    async fn reset_folder(&self, account: &mut Account, folder: &FolderState) -> Result<(), Error> {
        account.lease_id.ok_or(Error::Conflict)?;
        {
            let mut state = self.state.lock().unwrap();
            // A rebuild (same epoch) retires the feed's rows at once.
            if state
                .folders
                .get(&folder.folder.id)
                .is_some_and(|stored| stored.uid_validity == folder.uid_validity)
            {
                state.locations.retain(|l| l.folder_id != folder.folder.id);
            }
            let mut reset = folder.clone();
            reset.journal.clear();
            reset.uid_next = None;
            reset.messages = None;
            reset.highest_modseq = None;
            reset.last_full_sync = None;
            reset.full_sync_due = None;
            // The caller's progress for the new incarnation commits with the reset.
            state.folders.insert(folder.folder.id.clone(), reset);
        }
        self.write_health(account);
        Ok(())
    }
    async fn retiring(&self, _: &Account, _: &FolderId) -> Result<bool, Error> {
        Ok(false)
    }
    async fn remove_folder(
        &self,
        account: &mut Account,
        folder_id: &FolderId,
    ) -> Result<(), Error> {
        account.lease_id.ok_or(Error::Conflict)?;
        self.state.lock().unwrap().folders.remove(folder_id);
        self.write_health(account);
        Ok(())
    }
    async fn maintain(
        &self,
        account: &mut Account,
        now: DateTime<Utc>,
        vanished_before: DateTime<Utc>,
        reserved_before: DateTime<Utc>,
        batch: u32,
    ) -> Result<Maintenance, Error> {
        account.lease_id.ok_or(Error::Conflict)?;
        let batch = usize::try_from(batch).unwrap();
        let mut round = Maintenance::default();
        {
            let mut state = self.state.lock().unwrap();
            let epochs = state
                .folders
                .iter()
                .map(|(id, f)| (id.clone(), f.uid_validity))
                .collect::<BTreeMap<_, _>>();
            for location in state
                .locations
                .iter_mut()
                .filter(|l| {
                    l.uid.is_some()
                        && l.vanished_at.is_none()
                        && epochs.get(&l.folder_id).is_none_or(|epoch| {
                            *epoch != UidValidity::new(0) && *epoch != l.uid_validity
                        })
                })
                .take(batch)
            {
                location.vanished_at = Some(now);
                location.fresh_since = None;
                round.retired += 1;
            }
            {
                let mut unreadable = self.unreadable.lock().unwrap();
                let before = unreadable.len();
                unreadable.retain(|(folder, epoch, _), _| {
                    epochs.get(folder).is_some_and(|current| {
                        current.is_none() || *current == UidValidity::new(*epoch)
                    })
                });
                round.retired_unreadable = u32::try_from(before - unreadable.len()).unwrap();
            }
            let due = state
                .locations
                .iter()
                .filter(|l| l.uid.is_some() && l.vanished_at.is_some_and(|at| at < vanished_before))
                .take(batch)
                .map(|l| {
                    (
                        l.folder_id.clone(),
                        l.uid_validity,
                        l.uid,
                        l.message_id.clone(),
                    )
                })
                .collect::<Vec<_>>();
            state.locations.retain(|l| {
                !due.iter().any(|(folder, epoch, uid, _)| {
                    *folder == l.folder_id && *epoch == l.uid_validity && *uid == l.uid
                })
            });
            round.expired = u32::try_from(due.len()).unwrap();
            let orphaned = due
                .iter()
                .map(|(_, _, _, id)| id.clone())
                .collect::<BTreeSet<_>>();
            for id in orphaned {
                let kept = state.locations.iter().any(|l| l.message_id == id)
                    || state
                        .messages
                        .get(&id)
                        .is_some_and(|m| m.source_complete && m.draft_correlation.is_some());
                if !kept && state.messages.remove(&id).is_some() {
                    round.deleted_messages += 1;
                }
            }
            let expiring = state
                .locations
                .iter()
                .filter(|l| {
                    l.uid.is_none()
                        && l.fresh_since
                            .is_some_and(|reserved| reserved < reserved_before)
                })
                .map(|l| l.message_id.clone())
                .collect::<BTreeSet<_>>();
            let before = state.locations.len();
            state.locations.retain(|l| {
                l.uid.is_some()
                    || l.fresh_since
                        .is_none_or(|reserved| reserved >= reserved_before)
            });
            round.expired_reservations = u32::try_from(before - state.locations.len()).unwrap();
            // A reservation that was a message's last reference takes the message along.
            for id in expiring {
                let kept = state.locations.iter().any(|l| l.message_id == id)
                    || state
                        .messages
                        .get(&id)
                        .is_some_and(|m| m.source_complete && m.draft_correlation.is_some());
                if !kept && state.messages.remove(&id).is_some() {
                    round.deleted_messages += 1;
                }
            }
        }
        if round != Maintenance::default() {
            if round.deleted_messages > 0 {
                account.state.mark_notification_pending();
            }
            self.write_health(account);
        }
        Ok(round)
    }
    async fn unreadable_count(&self, _: &Account) -> Result<u32, Error> {
        Ok(u32::try_from(
            self.unreadable
                .lock()
                .unwrap()
                .values()
                .filter(|reason| **reason != UnreadableReason::Pending)
                .count(),
        )
        .unwrap())
    }
}

/// A server with no folders, for tests about admission and leases rather than mail.
pub(crate) struct EmptyReader;
#[async_trait::async_trait]
impl FolderReader for EmptyReader {
    fn caps(&self) -> crate::domain::sync_core::ServerCaps {
        Default::default()
    }
    async fn catalog(
        &mut self,
        _: &crate::domain::account_settings::FolderPreferences,
    ) -> Result<Vec<CatalogFolder>, Error> {
        Ok(Vec::new())
    }
    async fn status(
        &mut self,
        _: &str,
    ) -> Result<Option<crate::domain::sync_core::MailboxStatus>, Error> {
        Ok(None)
    }
    async fn select(
        &mut self,
        _: &str,
    ) -> Result<Option<crate::domain::sync_core::MailboxStatus>, Error> {
        Ok(None)
    }
    async fn fetch(&mut self, _: FetchSet, _: FetchItems, _: Option<ModSeq>) -> Result<(), Error> {
        Err(Error::Invalid)
    }
    async fn next_rows(&mut self, _: usize) -> Result<Option<FetchedRows>, Error> {
        Ok(None)
    }
    async fn abandon(&mut self) -> Result<(), Error> {
        Ok(())
    }
    fn set_deadline(&mut self, _: tokio::time::Instant) {}
    fn transfer_left(&self) -> usize {
        usize::MAX
    }
    fn response_limit(&self, _: bool) -> usize {
        0
    }
    async fn logout(self: Box<Self>) -> Result<(), Error> {
        Ok(())
    }
}
