//! What the packet service needs from the outside world.
//!
//! The ports are object-safe (`async_trait`) so the service is one concrete
//! type that the HTTP routes, the worker, and the agent tools all share.

use async_trait::async_trait;
use bytes::Bytes;
use chrono::{DateTime, Utc};
use rootcause::Report;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::models::{
    AccessId, ContractDatabase, ConvertedFrom, DocumentId, DocumentSource, Packet, PacketDocument,
    PacketError, PacketId, RecipientId,
};

/// Why the service refused or failed.
#[derive(Debug, thiserror::Error)]
pub enum ContractsError {
    /// A packet rule refused the change.
    #[error(transparent)]
    Packet(#[from] PacketError),
    /// The packet, document, or database does not exist for this caller, or
    /// Contracts is not enabled for them.
    #[error("not found")]
    NotFound,
    /// The signing link is unknown, used, voided, expired, or not yet this
    /// signer's turn.
    #[error("the link is not available")]
    LinkUnavailable,
    /// The file is not a PDF.
    #[error("the file is not a PDF")]
    NotPdf,
    /// The file is larger than a packet document may be.
    #[error("the file is too large")]
    TooLarge,
    /// The caller has sent too much mail in too short a time.
    #[error("too many requests")]
    RateLimited,
    /// Something outside the packet rules failed.
    #[error("internal error")]
    Internal(Report),
}

impl ContractsError {
    /// Wrap a failure from an adapter.
    pub fn internal(report: Report) -> Self {
        Self::Internal(report)
    }
}

/// A secret that opens a packet for one recipient. Only its hash is stored.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SigningSecret(String);

/// Bytes of randomness in a signing secret.
const SECRET_BYTES: usize = 32;

impl SigningSecret {
    /// A new random secret.
    pub fn generate() -> Self {
        let mut bytes = [0_u8; SECRET_BYTES];
        rand::fill(&mut bytes);
        Self(hex::encode(bytes))
    }

    /// A secret a caller presented. Anything that is not the shape
    /// [`Self::generate`] produces cannot match a stored hash and is refused
    /// before it is looked up.
    pub fn presented(value: &str) -> Option<Self> {
        let well_formed = value.len() == SECRET_BYTES * 2
            && value
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase());
        well_formed.then(|| Self(value.to_owned()))
    }

    /// What is stored and looked up in place of the secret.
    pub fn hash(&self) -> [u8; 32] {
        Sha256::digest(self.0.as_bytes()).into()
    }

    /// The secret itself, for the link a recipient is sent.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for SigningSecret {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SigningSecret(..)")
    }
}

/// What a stored secret lets its holder do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenGrant {
    /// Sign, while the packet still shows this access as the recipient's.
    Sign {
        /// The access the secret was issued for.
        access: AccessId,
    },
    /// Read a completed packet until the grant expires.
    View {
        /// When the grant ends.
        expires_at: DateTime<Utc>,
    },
}

/// A secret to store, hashed, with a packet change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewToken {
    /// SHA-256 of the secret.
    pub hash: [u8; 32],
    /// Who it is for.
    pub recipient: RecipientId,
    /// What it lets them do.
    pub grant: TokenGrant,
}

/// A stored secret, found by its hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredToken {
    /// The packet it opens.
    pub packet: PacketId,
    /// Who it is for.
    pub recipient: RecipientId,
    /// What it lets them do.
    pub grant: TokenGrant,
}

/// What a message tells its reader.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MailKind {
    /// A signer is asked to sign.
    Invitation,
    /// A signer is asked to sign again because the documents changed.
    Revised,
    /// A signer is reminded to sign.
    Reminder,
    /// A recipient is told everyone has signed.
    Completed,
    /// The sender is told everyone has signed.
    CompletedForSender,
    /// The sender is told a signer declined.
    Declined {
        /// Who declined.
        by: String,
        /// Why, in their words.
        reason: String,
    },
    /// A recipient is told the sender withdrew the packet.
    Voided {
        /// Why, in the sender's words.
        reason: String,
    },
    /// The sender is told the signing window closed.
    Expired,
    /// The sender, who signs too, is told it is now their turn.
    YourTurn,
    /// A recipient is told the packet was folded into another one.
    Superseded,
}

/// One message a packet owes someone. It waits in the outbox, so it holds
/// everything needed to write the mail later, including the link's secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailMessage {
    /// What the message says.
    #[serde(flatten)]
    pub kind: MailKind,
    /// The reader's name.
    pub to_name: String,
    /// The reader's address.
    pub to_email: String,
    /// The packet's title.
    pub packet_title: String,
    /// The sender's display name.
    pub sender_name: String,
    /// The sender's address, which replies go to.
    pub sender_email: String,
    /// The secret of the link the message carries, if it carries one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<SigningSecret>,
    /// The recipient the message is for, when it is for one of the packet's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipient_id: Option<RecipientId>,
}

/// A packet change to store in one transaction.
#[derive(Debug, Clone)]
pub struct Change {
    /// The packet as it is now.
    pub packet: Packet,
    /// Secrets to store with it.
    pub tokens: Vec<NewToken>,
    /// Mail it now owes.
    pub mail: Vec<MailMessage>,
    /// When the worker must next look at it, if ever.
    pub due_at: Option<DateTime<Utc>>,
}

/// Decides a packet's next state from its current one, inside the
/// transaction that holds its row.
pub type Decide = Box<dyn FnOnce(&Packet) -> Result<Change, ContractsError> + Send>;

/// Decides a merged packet from the target and the source, in that order.
pub type DecideMerge = Box<dyn FnOnce(&Packet, &Packet) -> Result<Change, ContractsError> + Send>;

/// Accepts or refuses a packet as it currently is, inside the transaction
/// that holds its row.
pub type Allow = Box<dyn FnOnce(&Packet) -> Result<(), ContractsError> + Send>;

/// Whose packets a caller may reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    /// Only packets this user owns.
    Owner(String),
    /// Any packet: the caller holds a signing secret, or is the worker.
    Any,
}

/// A stored PDF and who may read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredDocument {
    /// The document.
    pub id: DocumentId,
    /// Where its bytes are kept.
    pub file_id: String,
    /// Its name.
    pub name: String,
    /// How many pages it has.
    pub page_count: u32,
    /// How many bytes it is.
    pub byte_size: u64,
    /// SHA-256 of its bytes, in hex.
    pub sha256: String,
    /// Where the sender got it.
    pub source: DocumentSource,
    /// The format it was converted from, if any.
    pub converted_from: Option<ConvertedFrom>,
    /// The packet that holds it, once one does.
    pub packet: Option<PacketId>,
}

impl StoredDocument {
    /// The document as a packet lists it.
    pub fn listed(&self) -> PacketDocument {
        PacketDocument {
            id: self.id,
            name: self.name.clone(),
            page_count: self.page_count,
            source: self.source,
            converted_from: self.converted_from,
            sha256: self.sha256.clone(),
        }
    }
}

/// Mail waiting to be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedMail {
    /// The outbox row.
    pub id: uuid::Uuid,
    /// The packet that owes it.
    pub packet: PacketId,
    /// The message.
    pub message: MailMessage,
    /// How many times sending has been tried, this one included.
    pub attempts: u16,
}

/// Packets, their documents' records, their secrets, and their outbox.
///
/// Object-safe so the service has one concrete type.
#[async_trait]
pub trait PacketStore: Send + Sync + 'static {
    /// The user's databases, oldest first.
    async fn databases(&self, user: &str) -> Result<Vec<ContractDatabase>, Report>;

    /// Give a user who has no databases these ones, and return what they have.
    async fn seed_databases(
        &self,
        user: &str,
        starters: &[ContractDatabase],
    ) -> Result<Vec<ContractDatabase>, Report>;

    /// Add a database unless the user already has `limit` of them.
    async fn add_database(
        &self,
        user: &str,
        database: &ContractDatabase,
        limit: u32,
    ) -> Result<bool, Report>;

    /// A page of the user's packets, newest first, starting after `before`.
    async fn packets(
        &self,
        user: &str,
        before: Option<PacketId>,
        limit: u32,
    ) -> Result<Vec<Packet>, Report>;

    /// Up to `limit` of the user's packets changed after `since`, oldest
    /// change first, each with when it last changed.
    async fn changed_packets(
        &self,
        user: &str,
        since: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<(Packet, DateTime<Utc>)>, Report>;

    /// One packet, if the caller may reach it.
    async fn packet(&self, reach: &Reach, id: PacketId) -> Result<Option<Packet>, Report>;

    /// Store a new packet with what it owes, and attach its documents.
    async fn create(&self, user: &str, change: Change) -> Result<Packet, ContractsError>;

    /// Lock a packet, decide its next state, and store it with its secrets
    /// and mail. The packet's documents become exactly the ones it lists.
    async fn change(
        &self,
        reach: Reach,
        id: PacketId,
        decide: Decide,
    ) -> Result<Packet, ContractsError>;

    /// Lock two of the user's packets, store the merged target, and delete
    /// the source.
    async fn merge(
        &self,
        user: &str,
        target: PacketId,
        source: PacketId,
        decide: DecideMerge,
    ) -> Result<Packet, ContractsError>;

    /// Delete a packet the user owns if `allow` accepts its current state.
    async fn delete(&self, user: &str, id: PacketId, allow: Allow) -> Result<(), ContractsError>;

    /// The stored secret with this hash.
    async fn token(&self, hash: [u8; 32]) -> Result<Option<StoredToken>, Report>;

    /// Record a stored PDF that no packet holds yet.
    async fn add_document(&self, user: &str, document: &StoredDocument) -> Result<(), Report>;

    /// The user's documents among these ids.
    async fn documents(
        &self,
        user: &str,
        ids: &[DocumentId],
    ) -> Result<Vec<StoredDocument>, Report>;

    /// A document held by this packet.
    async fn packet_document(
        &self,
        packet: PacketId,
        id: DocumentId,
    ) -> Result<Option<StoredDocument>, Report>;

    /// Forget a document of the user's that no packet holds, returning where
    /// its bytes are kept.
    async fn forget_document(&self, user: &str, id: DocumentId) -> Result<Option<String>, Report>;

    /// Forget up to `limit` documents no packet has held since `before`,
    /// returning where their bytes are kept.
    async fn forget_unattached(
        &self,
        before: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<String>, Report>;

    /// Up to `limit` packets whose expiry or reminder is due.
    async fn due_packets(&self, now: DateTime<Utc>, limit: u32) -> Result<Vec<PacketId>, Report>;

    /// Have the worker leave a due packet alone until `until`, after it
    /// failed to handle it.
    async fn put_off(&self, id: PacketId, until: DateTime<Utc>) -> Result<(), Report>;

    /// Take up to `limit` messages that are due, counting the attempt and
    /// putting each off until its next retry.
    async fn claim_mail(&self, limit: u32) -> Result<Vec<QueuedMail>, Report>;

    /// Drop a message that was sent or given up on.
    async fn finish_mail(&self, id: uuid::Uuid) -> Result<(), Report>;
}

/// Where PDF bytes are kept.
///
/// Object-safe so the service has one concrete type.
#[async_trait]
pub trait DocumentFiles: Send + Sync + 'static {
    /// Keep these bytes for `owner` and return where they are.
    async fn put(&self, owner: &str, name: &str, bytes: Bytes) -> Result<String, Report>;

    /// Read bytes back.
    async fn read(&self, file_id: &str) -> Result<Bytes, Report>;

    /// Delete bytes. Deleting what is already gone succeeds.
    async fn delete(&self, file_id: &str) -> Result<(), Report>;
}

/// What became of a message handed to the mailer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// It was accepted for delivery.
    Sent,
    /// The address has bounced or complained before, so nothing was sent.
    Suppressed,
}

/// Sends a packet's mail.
///
/// Object-safe so the service has one concrete type.
#[async_trait]
pub trait Mailer: Send + Sync + 'static {
    /// Write and send one message.
    async fn deliver(&self, message: &MailMessage) -> Result<Delivery, Report>;
}

/// Who a sender is, for the mail sent in their name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sender {
    /// Their display name.
    pub name: String,
    /// Their address.
    pub email: String,
}

/// Facts about a Macro user the service does not own.
///
/// Object-safe so the service has one concrete type.
#[async_trait]
pub trait Accounts: Send + Sync + 'static {
    /// Whether Contracts is enabled for this user. A failed check is "no".
    async fn enabled(&self, user: &str) -> bool;

    /// The user's name and address.
    async fn sender(&self, user: &str) -> Result<Sender, Report>;

    /// Count `messages` against the user's mail allowance. `false` means the
    /// allowance is spent and nothing was counted.
    async fn allow_mail(&self, user: &str, messages: u32) -> Result<bool, Report>;
}

/// The current time.
pub trait Clock: Send + Sync + 'static {
    /// Now, to the millisecond.
    fn now(&self) -> DateTime<Utc>;
}

/// A document to store.
#[derive(Debug, Clone)]
pub struct DocumentUpload {
    /// Its name, without an extension.
    pub name: String,
    /// The PDF.
    pub bytes: Bytes,
    /// How many pages the sender's browser counted in it.
    pub page_count: u32,
    /// Where the sender got it.
    pub source: DocumentSource,
    /// The format it was converted from, if any.
    pub converted_from: Option<ConvertedFrom>,
}
