//! Small ports for account persistence, credential encryption and mail protocols.
use super::models::*;
use super::sync_core;
use chrono::{DateTime, Utc};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

/// Whether an organization write failed before transport admission or after it
/// could have changed provider state. Only admission refusal can be retried.
#[derive(Debug, thiserror::Error)]
pub enum ApplyError {
    /// No command session was admitted and no provider mutation was attempted.
    #[error("organization write not started: {0}")]
    NotStarted(Error),
    /// Provider I/O began; the operation must not be replayed on a busy error.
    #[error("organization write outcome: {0}")]
    Uncertain(Error),
}
impl ApplyError {
    pub(crate) fn into_error(self) -> Error {
        match self {
            Self::NotStarted(error) => error,
            Self::Uncertain(Error::AccountBusy) => Error::ConnectionUnavailable,
            Self::Uncertain(error) => error,
        }
    }
}

/// What IMAP established about the exact Sent copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SentCopy {
    /// One exact copy was found or the server acknowledged APPEND.
    Copied,
    /// The folder exists and no exact copy was found.
    NotFound,
    /// The account has no configured or detected Sent folder.
    NoSentFolder,
    /// The server refused APPEND with a tagged NO or BAD, so it stored nothing.
    AppendRefused,
    /// The connection failed before any byte of the APPEND command was
    /// written, so the server cannot have stored it.
    AppendNotSent,
}

/// The durable fences an SMTP submission crosses. The transport calls them in
/// order on one connection; the caller owns the persistence behind them.
#[async_trait::async_trait]
pub trait SubmissionFence: Send {
    /// The message body, without its terminating dot, has reached the peer.
    /// Commit that the peer may now accept it. An error abandons the
    /// transaction before the terminator: the peer cannot accept a message
    /// whose terminator it never received, so nothing was submitted.
    async fn before_terminator(&mut self) -> Result<(), Error>;
    /// The peer answered the terminator with 250. Record that first, before
    /// the transport pools its connection or the caller does anything else.
    async fn accepted(&mut self);
}

/// Commits that an APPEND may store the Sent copy, immediately before the
/// command that can. An error stops the attempt before APPEND is sent.
#[async_trait::async_trait]
pub trait AppendGate: Send {
    /// Persist the attempt; later recovery only searches unless APPEND is refused.
    async fn open(&mut self) -> Result<(), Error>;
}

/// A scoped snapshot, optionally carrying a fenced command lease. The service never exposes ciphertext.
pub struct Account {
    /// Exact access binding.
    pub binding: Binding,
    /// Credential owner.
    pub user_id: String,
    /// Context-bound KMS ciphertext.
    pub ciphertext: Vec<u8>,
    /// Serialized engine state.
    pub state: AccountState,
    /// Hashes of rows loaded by this operation, for bounded differential persistence.
    pub checkpoint: std::collections::BTreeMap<(StateEntryKind, String), [u8; 32]>,
    /// Current compare-and-swap revision.
    pub revision: i64,
    /// Folder preference revision observed when this snapshot was loaded.
    pub folder_preferences_revision: i64,
    /// The snapshot holds draft metadata and publishes folder state under the observed preferences.
    pub loaded_for_sync: bool,
    /// Distributed write lease; None is a read-only snapshot.
    pub lease_id: Option<Uuid>,
}

/// The persisted components of an account snapshot, in storage-key order.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    strum::EnumString,
    strum::AsRefStr,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum StateEntryKind {
    /// Draft attachment data.
    Attachment,
    /// Folder journal event.
    Change,
    /// Draft and submission state.
    Draft,
    /// Folder metadata.
    Folder,
    /// Exact send content, kept out of synchronization metadata hydration.
    FrozenSubmission,
    /// Complete MIME for a sent message awaiting a readable provider copy.
    SentSource,
    /// Remote message location.
    Location,
    /// Logical message metadata.
    Message,
    /// Message-to-thread mapping.
    Thread,
    /// Draft upload checkpoint.
    Upload,
}

/// The bounded facts needed by one use case; only synchronization loads the full index.
#[derive(Debug, Clone)]
pub enum StateSelection {
    /// Account scalars without any indexed folder or message rows.
    Health,
    /// Folders, their counters and draft Message-IDs; mailbox rows are read page by page.
    Sync,
    /// Small folder catalog and health only.
    Catalog,
    /// One logical message and its remote locations.
    Message(MessageId),
    /// Latest inbox messages, capped by the domain.
    Recent(u32),
    /// One editable draft, its uploads and optional reply parent.
    Draft {
        /// Stable draft identity.
        id: MessageId,
        /// Optional message whose thread is inherited.
        reply_to: Option<MessageId>,
    },
    /// One upload and its owning draft.
    Upload(Uuid),
    /// One folder page, with a stable initial key or journal sequence.
    Changes {
        /// Folder whose indexed entries are read.
        folder: FolderId,
        /// Initial scan key; None selects incremental journal records.
        after: Option<String>,
        /// Previously committed journal sequence.
        sequence: u64,
    },
}

/// Short-lived encrypted verification row.
pub struct VerifiedAccount {
    /// Public promotion token.
    pub verification: Verification,
    /// Original owner.
    pub user_id: String,
    /// Encrypted settings, bound to the verification id.
    pub ciphertext: Vec<u8>,
    /// Link that already consumed this token, for idempotent retries.
    pub consumed_by: Option<Uuid>,
}

/// Persistence mechanics, independent from the use-case policy.
#[async_trait::async_trait]
pub trait Repository: FolderIndex {
    /// Atomically admit verification before attempting any upstream login:
    /// count each `attempts` scope, and refuse while a `failures` scope is at
    /// its cap without counting it.
    async fn admit_verification(
        &self,
        attempts: &[(String, i32)],
        failures: &[(String, i32)],
    ) -> Result<(), Error>;
    /// Count a login the server rejected against its failure scopes.
    async fn record_verification_failure(&self, failures: &[(String, i32)]) -> Result<(), Error>;
    /// Restore bounded per-host timing evidence, without retaining the hostname.
    async fn idle_state(
        &self,
        host_hash: &str,
    ) -> Result<Option<super::adaptive_idle::IdleState>, Error>;
    /// Store the pure learner state after an observed IDLE session.
    async fn save_idle_state(
        &self,
        host_hash: &str,
        state: &super::adaptive_idle::IdleState,
    ) -> Result<(), Error>;
    /// Claim or renew a long-lived connection owner, separately from command leases.
    async fn claim_owner(&self, binding: Binding, owner: Uuid) -> Result<bool, Error>;
    /// Check the exact live owner without extending or transferring its lease.
    async fn holds_owner(&self, binding: Binding, owner: Uuid) -> Result<bool, Error>;
    /// Relinquish this exact owner only after closing its sockets.
    async fn release_owner(&self, binding: Binding, owner: Uuid) -> Result<(), Error>;
    /// Save a new expiring verification.
    async fn put_verification(&self, value: VerifiedAccount) -> Result<(), Error>;
    /// Load a verification, including a prior consumption marker.
    async fn verification(&self, id: Uuid) -> Result<VerifiedAccount, Error>;
    /// Atomically promote the verification into its one link.
    async fn connect(
        &self,
        binding: Binding,
        user_id: &str,
        ciphertext: Option<Vec<u8>>,
        verification: Uuid,
    ) -> Result<(), Error>;
    /// Read only encrypted credentials for an already fenced connection owner.
    async fn credentials(&self, binding: Binding) -> Result<(String, Vec<u8>), Error>;
    /// Claim one account for a bounded operation, checking both generations.
    async fn acquire(&self, binding: Binding) -> Result<Account, Error>;
    /// Acquire only the facts required by one operation.
    async fn acquire_scoped(
        &self,
        binding: Binding,
        selection: StateSelection,
    ) -> Result<Account, Error>;
    /// Read one consistent snapshot without taking a command lease. Release the
    /// database transaction before returning; remote content IO happens later.
    async fn read_scoped(
        &self,
        binding: Binding,
        selection: StateSelection,
    ) -> Result<Account, Error>;
    /// Recheck the original owner, active state and generations after remote IO.
    async fn validate_read(&self, account: &Account) -> Result<(), Error>;
    /// Read one pending send's frozen content under the existing account lease.
    async fn frozen_submission(
        &self,
        account: &Account,
        draft_id: &MessageId,
    ) -> Result<Option<serde_json::Value>, Error>;
    /// Persist under the lease and increment the expected revision.
    async fn save(&self, account: &mut Account) -> Result<(), Error>;
    /// Persist only health and admission scalars, without revisiting the loaded index.
    async fn save_health(&self, account: &mut Account) -> Result<(), Error>;
    /// Renew a long-running remote operation without rewriting mailbox state.
    async fn renew(&self, account: &Account) -> Result<(), Error>;
    /// Release this exact lease without overwriting a successor's work.
    async fn release(&self, account: &Account) -> Result<(), Error>;
    /// Idempotently delete the account when its binding still matches.
    async fn delete(&self, binding: Binding) -> Result<(), Error>;
    /// Current bindings for the scheduler, bounded by instance capacity.
    async fn bindings(&self, limit: i64, retained_links: &[Uuid]) -> Result<Vec<Binding>, Error>;
}

/// Password encryption; associated context prevents row substitution.
#[async_trait::async_trait]
pub trait CredentialCipher: Send + Sync {
    /// Encrypt the encoded credentials, bound to this object and owner.
    async fn encrypt(&self, id: Uuid, owner: &str, value: &Credentials) -> Result<Vec<u8>, Error>;
    /// Decrypt only for its original object and owner.
    async fn decrypt(&self, id: Uuid, owner: &str, ciphertext: &[u8])
    -> Result<Credentials, Error>;
}

/// Remote message facts. All identifiers remain scoped by their owning folder.
#[derive(Clone)]
pub struct RemoteMessage {
    /// Raw Gmail labels; None selects ordinary folder semantics.
    pub gmail_labels: Option<Vec<String>>,
    /// UID.
    pub uid: Uid,
    /// Flags, including keywords.
    pub flags: Vec<String>,
    /// Header source used for indexing without downloading bodies.
    pub mime: std::sync::Arc<[u8]>,
    /// Server RFC822.SIZE, used with headers/date for move identity.
    pub size: u32,
    /// Server INTERNALDATE.
    pub received_at: DateTime<Utc>,
    /// Server MODSEQ, if available.
    pub modseq: Option<ModSeq>,
    /// Gmail's immutable message id, when available.
    pub gmail_message_id: Option<u64>,
    /// Native RFC8474 EMAILID, already wrapped in an opaque provider id.
    pub native_message_id: Option<String>,
    /// Native RFC8474 THREADID or Gmail X-GM-THRID.
    pub native_thread_id: Option<ThreadId>,
}

/// SMTP result plus an account-wide deadline penalty hint, independent of public delivery outcome.
#[derive(Debug, Clone)]
pub struct TransportSubmission {
    /// Definitive acknowledgment or uncertain acceptance.
    pub outcome: SubmissionOutcome,
    /// The configured submission deadline expired, requiring a ten-minute account penalty.
    pub deadline_exceeded: bool,
}

/// Native mapping from an acknowledged organization write.
#[derive(Debug, Clone, Default)]
pub struct RemoteWriteReceipt {
    /// Destination UIDVALIDITY and UID when UIDPLUS returned COPYUID.
    pub destination_uid: Option<(UidValidity, Uid)>,
}

/// The supported safe IMAP write vocabulary; no caller supplies a raw command.
pub enum RemoteAction {
    /// Apply only if the server supports the observed MODSEQ (never interpolate an unchecked token).
    IfUnchanged {
        /// Observed server MODSEQ.
        modseq: ModSeq,
        /// Desired operation.
        action: Box<RemoteAction>,
    },
    /// Set or clear one validated flag.
    Flag {
        /// Validated standard flag.
        flag: String,
        /// Whether the flag should be present.
        enabled: bool,
    },
    /// Replace user keywords, retaining standard system flags.
    Keywords(Vec<String>),
    /// Change only catalog-resolved Gmail labels, retaining other system labels.
    GmailLabels {
        /// Labels to add, except the read-only All Mail marker.
        add: Vec<String>,
        /// Labels to remove.
        remove: Vec<String>,
    },
    /// Move to a catalog-resolved folder.
    Move(String),
}

/// Why a bounded folder watch ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
pub enum WaitOutcome {
    /// The selected status or an unsolicited response differs from the committed snapshot.
    Changed,
    /// A quiet watch ended without completing an active IDLE interval.
    Restarted,
    /// The server stayed connected for the full planned IDLE interval.
    IdleCompleted,
    /// An established connection closed while the server was in IDLE.
    IdleDisconnected {
        /// Elapsed time in IDLE, excluding setup and authentication.
        quiet_ms: u64,
        /// Elapsed time since the authenticated session was established.
        age_ms: u64,
    },
    /// A physical baseline cannot be established; retry synchronization with backoff.
    BaselineUnavailable,
}

/// Mail protocol operations. Object safety lets the service share a pooled transport.
#[async_trait::async_trait]
pub trait MailTransport: Send + Sync {
    /// Reclaim expired spare sockets during the scheduler's bounded maintenance interval.
    async fn maintenance(&self);
    /// Close cached authenticated sockets for a retired binding.
    async fn disconnect(&self, binding: Binding) -> Result<(), Error>;
    /// Verify both endpoints without saving credentials or sending a message.
    async fn verify(&self, credentials: &Credentials) -> Result<(), Error>;
    /// Verify both endpoints and capture safe, optionally supported capability information.
    async fn verify_features(
        &self,
        credentials: &Credentials,
    ) -> Result<Option<super::server_features::ServerFeatures>, Error>;
    /// Open a protocol session for one synchronization pass.
    async fn open_folders(&self, credentials: &Credentials)
    -> Result<Box<dyn FolderReader>, Error>;
    /// Read one current header/organization snapshot without downloading its body.
    async fn message(
        &self,
        credentials: &Credentials,
        folder: &str,
        epoch: UidValidity,
        uid: Uid,
    ) -> Result<Option<RemoteMessage>, Error>;
    /// Download one source lazily, validating the folder epoch before reading bytes.
    async fn source(
        &self,
        credentials: &Credentials,
        folder: &str,
        epoch: UidValidity,
        uid: Uid,
    ) -> Result<Vec<u8>, Error>;
    /// Compare the selected folder to committed catalog state before arming IDLE.
    /// A planned absolute restart is successful even while the server sends keepalives.
    async fn wait_change(
        &self,
        credentials: &Credentials,
        committed: &[FolderState],
        idle_seconds: u64,
    ) -> Result<WaitOutcome, Error>;
    /// Watch one catalog-resolved extra folder, never a caller-provided unscoped name.
    async fn wait_folder(
        &self,
        credentials: &Credentials,
        committed: &FolderState,
        idle_seconds: u64,
    ) -> Result<WaitOutcome, Error>;
    /// Apply an organization operation to one account-scoped UID.
    /// NotStarted is permitted only before command-session admission; once any
    /// mutation can have started, every failure must be Uncertain.
    async fn apply(
        &self,
        credentials: &Credentials,
        folder: &str,
        epoch: UidValidity,
        uid: Uid,
        action: RemoteAction,
    ) -> Result<RemoteWriteReceipt, ApplyError>;
    /// SMTP submit once. Everything before the terminating dot is replayable:
    /// the transport writes the body, then calls `fence.before_terminator`,
    /// and sends the dot only once that succeeded. Preserve the admission
    /// deadline through every pre-body connection attempt. The final reply
    /// arrives no later than that deadline plus SUBMISSION_DATA_BUDGET; expiry
    /// after the dot remains Unknown.
    async fn submit(
        &self,
        credentials: &Credentials,
        from: &str,
        recipients: &[String],
        mime: &[u8],
        pre_body_deadline: tokio::time::Instant,
        fence: &mut dyn SubmissionFence,
    ) -> Result<TransportSubmission, Error>;
    /// Reconcile Sent by Message-ID. With a gate, APPEND the copy when no exact
    /// one exists, opening the gate just before the command. Without one,
    /// `Copied` requires an exact Message-ID in an existing Sent folder.
    async fn save_sent(
        &self,
        credentials: &Credentials,
        message_id: &str,
        mime: &[u8],
        append: Option<&mut dyn AppendGate>,
    ) -> Result<SentCopy, Error>;
}

/// Link-scoped wakeup publication after a committed journal or credential health change.
#[async_trait::async_trait]
pub trait Notifier: Send + Sync {
    /// Notify the email domain without including any mail or credential content.
    async fn notify(&self, notification: Notification) -> Result<(), Error>;
}

/// Host-side configuration changes (enrollment, settings, reconnects) that
/// should wake a running account before its next poll.
#[async_trait::async_trait]
pub trait ConfigurationFeed: Send + Sync {
    /// Pass every changed link to `wake` until `stopped`, reconnecting as needed.
    async fn follow(
        &self,
        wake: &(dyn Fn(uuid::Uuid) + Send + Sync),
        stopped: tokio_util::sync::CancellationToken,
    );
}

/// A folder as LIST, role detection and the owner's preferences describe it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogFolder {
    /// Exposed folder, with its effective role and feed admission.
    pub folder: Folder,
    /// Original wire name. A Gmail label feed carries All Mail's path.
    pub path: String,
    /// Server-detected role before owner overrides.
    pub detected_role: Option<FolderRole>,
    /// Gmail label this feed represents.
    pub virtual_label: Option<String>,
    /// Scanned on the server: monitored plain folders and Gmail's All Mail, Spam and Trash.
    pub physical: bool,
}

/// Which server rows a FETCH requests. Every set is bounded by SELECT's UIDNEXT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchSet {
    /// A full-scan or new-mail window: at most `WINDOW_ROW_LIMIT` rows, else abandoned
    /// with `FetchedRows::overflow`.
    Window(sync_core::UidRange),
    /// A CHANGEDSINCE stream over the folder, read in bounded chunks of any count.
    Stream(sync_core::UidRange),
    /// Exactly these UIDs, for header fetches; the reader may split them further.
    Uids(Vec<Uid>),
}

/// The items a FETCH requests besides UID and FLAGS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FetchItems {
    /// INTERNALDATE, RFC822.SIZE and BODY.PEEK[HEADER].
    pub headers: bool,
}

/// One folder-scoped protocol session for a synchronization pass. Object safe
/// because the engine holds `Arc<dyn MailTransport>`.
#[async_trait::async_trait]
pub trait FolderReader: Send {
    /// Extensions enabled on this session.
    fn caps(&self) -> sync_core::ServerCaps;
    /// The bounded folder catalog under the owner's preferences.
    async fn catalog(
        &mut self,
        preferences: &super::account_settings::FolderPreferences,
    ) -> Result<Vec<CatalogFolder>, Error>;
    /// STATUS without SELECT; None when the server refuses the folder.
    async fn status(&mut self, path: &str) -> Result<Option<sync_core::MailboxStatus>, Error>;
    /// SELECT, with CONDSTORE when enabled; None when the server refuses it.
    async fn select(&mut self, path: &str) -> Result<Option<sync_core::MailboxStatus>, Error>;
    /// Start one UID FETCH on the selected folder.
    async fn fetch(
        &mut self,
        set: FetchSet,
        items: FetchItems,
        changed_since: Option<ModSeq>,
    ) -> Result<(), Error>;
    /// The next at most `max` rows of the running FETCH; None after its tagged OK.
    /// Header bytes come back beside rows when `items.headers` was requested.
    async fn next_rows(&mut self, max: usize) -> Result<Option<FetchedRows>, Error>;
    /// Drop the running FETCH, if any, leaving the folder selected on a usable
    /// session (replaced and epoch-checked when the FETCH was still streaming).
    async fn abandon(&mut self) -> Result<(), Error>;
    /// The absolute deadline of every later read: a response still arriving then is
    /// dropped and its chunk marked `cut`.
    fn set_deadline(&mut self, deadline: tokio::time::Instant);
    /// Bytes this pass may still read across its sessions.
    fn transfer_left(&self) -> usize;
    /// The most bytes one FETCH response may take, with or without headers.
    fn response_limit(&self, headers: bool) -> usize;
    /// Close the session.
    async fn logout(self: Box<Self>) -> Result<(), Error>;
}

/// A chunk of one FETCH response.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FetchedRows {
    /// The rows, as `reconcile_page` takes them.
    pub page: sync_core::ServerPage,
    /// Header blocks by UID, when requested. A header over
    /// `MAX_MESSAGE_HEADER_BYTES` is absent and listed in `oversized`.
    pub headers: BTreeMap<Uid, Vec<u8>>,
    /// UIDs whose header block exceeded the per-message limit.
    pub oversized: Vec<Uid>,
    /// A full-scan window returned more than `WINDOW_ROW_LIMIT` rows or bytes: the
    /// FETCH was abandoned on a fresh, epoch-checked session and these rows are only
    /// a sample to narrow the window with. Nothing may be inferred from them.
    pub overflow: bool,
    /// For exact UIDs: this chunk ends one UID FETCH attempt (a sub-batch, a half
    /// after an oversized reply, or a lone UID's metadata). The reader issues the next
    /// attempt only on the next `next_rows`, so the caller can check its budget
    /// between attempts.
    pub attempt_done: bool,
    /// With `attempt_done`: another attempt of this FETCH is queued. The caller grants
    /// and charges it before the next `next_rows`; without one the FETCH is complete.
    pub more_attempts: bool,
    /// The attempt reached the pass deadline and was dropped; the session is
    /// replaced before the next command. The rows are only a sample, as with
    /// `overflow`.
    pub cut: bool,
}

/// Why a location holds no message yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
pub enum UnreadableReason {
    /// Seen by a metadata FETCH; its headers are fetched in bounded batches.
    Pending,
    /// The header block exceeded `MAX_MESSAGE_HEADER_BYTES`.
    HeaderTooLarge,
    /// The server returned no header block or no INTERNALDATE/size for it.
    Incomplete,
    /// The header block could not be parsed.
    Malformed,
}

/// A folder incarnation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FolderKey {
    /// Folder id.
    pub folder_id: FolderId,
    /// UIDVALIDITY.
    pub uid_validity: UidValidity,
}

/// A location the next repair refetches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepairRow {
    /// UID.
    pub uid: Uid,
    /// Why it holds no message; None for a known message whose flags are stale.
    pub reason: Option<UnreadableReason>,
}

/// Everything one page changes, written in one fenced transaction. Writes are
/// keyed, so a page that meets the same message twice writes it once.
#[derive(Debug, Clone, Default)]
pub struct PageCommit {
    /// Folders whose metadata, journal or progress changed; their `journal` holds
    /// only the entries to append.
    pub folders: Vec<FolderState>,
    /// New or updated locations by (folder, UIDVALIDITY, UID).
    pub locations: BTreeMap<(FolderId, Option<UidValidity>, Option<Uid>), Location>,
    /// Locations found gone at the commit time.
    pub vanished: Vec<sync_core::identity::Locator>,
    /// Pending-vanish locations consumed by a move, and relinked arrivals.
    pub removed_locations: Vec<sync_core::identity::Locator>,
    /// Move reservations consumed, by (folder, message).
    pub removed_reservations: Vec<(FolderId, MessageId)>,
    /// UIDs that hold no message yet, per folder incarnation.
    pub unreadable: Vec<(FolderKey, Uid, UnreadableReason)>,
    /// Known messages whose flags a reply left stale, per folder incarnation.
    pub stale: Vec<(FolderKey, Uid)>,
    /// New or updated messages by id.
    pub messages: BTreeMap<MessageId, Message>,
    /// Messages replaced by a relink.
    pub removed_messages: Vec<MessageId>,
    /// Header references to thread ids.
    pub thread_refs: BTreeMap<String, ThreadId>,
    /// Drafts whose Sent copy arrived.
    pub drafts: BTreeMap<MessageId, DraftState>,
}

impl PageCommit {
    /// Record a location; a later write of the same locator replaces it.
    pub fn location(&mut self, location: Location) {
        self.locations.insert(
            (
                location.folder_id.clone(),
                location.uid_validity,
                location.uid,
            ),
            location,
        );
    }
    /// Whether the page changes anything.
    pub fn is_empty(&self) -> bool {
        self.folders.is_empty()
            && self.locations.is_empty()
            && self.vanished.is_empty()
            && self.removed_locations.is_empty()
            && self.removed_reservations.is_empty()
            && self.unreadable.is_empty()
            && self.stale.is_empty()
            && self.messages.is_empty()
            && self.removed_messages.is_empty()
            && self.thread_refs.is_empty()
            && self.drafts.is_empty()
    }
}

/// What one bounded maintenance round changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Maintenance {
    /// Live locations of replaced epochs or removed folders made pending vanishes.
    pub retired: u32,
    /// Unreadable locations of replaced epochs or removed folders deleted.
    pub retired_unreadable: u32,
    /// Queued incarnations still to retire after this round.
    pub retirements_left: bool,
    /// Pending vanishes past `VANISHED_WINDOW` deleted.
    pub expired: u32,
    /// Messages deleted because no location was left.
    pub deleted_messages: u32,
    /// Move reservations past `MOVE_RESERVATION_TTL` deleted.
    pub expired_reservations: u32,
}

impl Maintenance {
    /// Whether a further round may find more.
    pub fn more(&self, batch: u32) -> bool {
        self.retirements_left
            || self.retired >= batch
            || self.retired_unreadable >= batch
            || self.expired >= batch
            || self.expired_reservations >= batch
    }
}

/// Repair work a folder incarnation still owes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OwedRepairs {
    /// Pending headers or stale flags: retried next pass.
    pub soon: bool,
    /// Unreadable headers: retried after `UNREADABLE_RETRY`.
    pub unreadable: bool,
}

/// The per-folder synchronization index. Object safe because the engine holds
/// `Arc<dyn Repository>`, of which this is a supertrait.
#[async_trait::async_trait]
pub trait FolderIndex: Send + Sync {
    /// The UID of the `rows`-th live location after `after`, if there are that many.
    async fn window_end(
        &self,
        account: &Account,
        key: &FolderKey,
        after: u32,
        rows: u32,
    ) -> Result<Option<Uid>, Error>;
    /// Live, pending and unreadable locations of `range`, without headers.
    async fn read_range(
        &self,
        account: &Account,
        key: &FolderKey,
        range: sync_core::UidRange,
    ) -> Result<Vec<sync_core::StoredRow>, Error>;
    /// Live, pending and unreadable locations of exactly these UIDs.
    async fn read_uids(
        &self,
        account: &Account,
        key: &FolderKey,
        uids: &[Uid],
    ) -> Result<Vec<sync_core::StoredRow>, Error>;
    /// Live readable locations above `after`, at most `limit`, ascending.
    async fn read_locations(
        &self,
        account: &Account,
        key: &FolderKey,
        after: u32,
        limit: u32,
    ) -> Result<Vec<Location>, Error>;
    /// Rows a repair refetches above `after`, ascending, at most `limit`: pending
    /// and stale rows, and unreadable ones when `unreadable` is set.
    async fn read_repairs(
        &self,
        account: &Account,
        key: &FolderKey,
        after: u32,
        limit: u32,
        unreadable: bool,
    ) -> Result<Vec<RepairRow>, Error>;
    /// Which kinds of repair the folder incarnation still owes.
    async fn owed_repairs(&self, account: &Account, key: &FolderKey) -> Result<OwedRepairs, Error>;
    /// Live readable locations at exactly these UIDs of these folders, all in the
    /// incarnation `uid_validity` (a physical folder and its label feeds).
    async fn locations_at(
        &self,
        account: &Account,
        folders: &[FolderId],
        uid_validity: UidValidity,
        uids: &[Uid],
    ) -> Result<Vec<Location>, Error>;
    /// Of `message_ids`, those with a live location in `key`'s incarnation at a UID
    /// not in `excluding`.
    async fn members(
        &self,
        account: &Account,
        key: &FolderKey,
        message_ids: &[MessageId],
        excluding: &[Uid],
    ) -> Result<BTreeSet<MessageId>, Error>;
    /// Of `message_ids`, those with a live location in a current folder incarnation,
    /// other than `excluding`.
    async fn live_messages(
        &self,
        account: &Account,
        message_ids: &[MessageId],
        excluding: &[sync_core::identity::Locator],
    ) -> Result<BTreeSet<MessageId>, Error>;
    /// For each of `message_ids`, one live location in a current folder incarnation
    /// outside `skip_folders` and other than `excluding`, lowest folder and UID first,
    /// chosen before any limit: where a message lives once these rows are gone.
    async fn canonical_locations(
        &self,
        account: &Account,
        message_ids: &[MessageId],
        excluding: &[sync_core::identity::Locator],
        skip_folders: &[FolderId],
    ) -> Result<BTreeMap<MessageId, Location>, Error>;
    /// Of `message_ids`, those with an unexpired move reservation in a folder other
    /// than `destination` at `now`.
    async fn reserved_elsewhere(
        &self,
        account: &Account,
        message_ids: &[MessageId],
        destination: &str,
        now: DateTime<Utc>,
    ) -> Result<BTreeSet<MessageId>, Error>;
    /// Locations of these messages, at most `IDENTITY_FANOUT_LIMIT` per message, for
    /// heuristics only: the set may be truncated.
    async fn locations_of(
        &self,
        account: &Account,
        message_ids: &[MessageId],
    ) -> Result<Vec<Location>, Error>;
    /// Identity candidates with these digests, at most `FINGERPRINT_LOOKUP_BATCH`
    /// digests and `IDENTITY_FANOUT_LIMIT` rows each: pending vanishes, recent fresh
    /// arrivals, rows of replaced incarnations, and move reservations for
    /// `destination` younger than `MOVE_RESERVATION_TTL` at `now`, newest first (as
    /// UID-0 locations whose `fresh_since` is the reservation time); no reservations
    /// without a destination.
    async fn candidates(
        &self,
        account: &Account,
        fingerprints: &[MessageFingerprint],
        destination: Option<&str>,
        now: DateTime<Utc>,
    ) -> Result<Vec<Location>, Error>;
    /// Message metadata of changed or relinked messages, without their headers.
    async fn messages(&self, account: &Account, ids: &[MessageId]) -> Result<Vec<Message>, Error>;
    /// Thread ids of these header references.
    async fn thread_refs(
        &self,
        account: &Account,
        references: &[String],
    ) -> Result<BTreeMap<String, ThreadId>, Error>;
    /// Drafts whose frozen or current Message-ID is one of these (without angle
    /// brackets), keyed by that Message-ID, with content projected to it.
    async fn sent_drafts(
        &self,
        account: &Account,
        message_ids: &[String],
    ) -> Result<BTreeMap<String, (MessageId, DraftState)>, Error>;
    /// Write one page under the lease fence, with the account's health and wake intent.
    async fn apply(
        &self,
        account: &mut Account,
        commit: PageCommit,
        now: DateTime<Utc>,
    ) -> Result<(), Error>;
    /// Store the counters a scan or partial sync started from and clear its progress.
    async fn checkpoint(&self, account: &mut Account, folder: &FolderState) -> Result<(), Error>;
    /// UIDVALIDITY changed: the folder takes the new epoch, its journal restarts, its
    /// counters are cleared and its progress becomes `folder.progress`, in one
    /// commit with its metadata. Maintenance retires older locations.
    /// With the same epoch, a label feed is rebuilt: every current row is hidden at
    /// once and deleted by maintenance.
    async fn reset_folder(&self, account: &mut Account, folder: &FolderState) -> Result<(), Error>;
    /// Whether rows of `folder_id` still wait for retirement.
    async fn retiring(&self, account: &Account, folder_id: &FolderId) -> Result<bool, Error>;
    /// The folder left the catalog: drop its metadata, journal and state.
    /// Maintenance retires its locations.
    async fn remove_folder(&self, account: &mut Account, folder_id: &FolderId)
    -> Result<(), Error>;
    /// One fenced round of at most `batch` rows per step: retire the next queued
    /// replaced incarnation (live rows become pending vanishes, unreadable rows go),
    /// expire pending vanishes older than `vanished_before` and move reservations
    /// older than `reserved_before`, and delete the messages either leaves without a
    /// location or reservation (an app-sent fallback is kept).
    async fn maintain(
        &self,
        account: &mut Account,
        now: DateTime<Utc>,
        vanished_before: DateTime<Utc>,
        reserved_before: DateTime<Utc>,
        batch: u32,
    ) -> Result<Maintenance, Error>;
    /// Unreadable and pending locations of the account.
    async fn unreadable_count(&self, account: &Account) -> Result<u32, Error>;
}
