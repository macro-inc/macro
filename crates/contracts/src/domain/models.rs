//! The packet aggregate, as it is stored and as the web app reads it.
//!
//! Field names serialize in camelCase and match
//! `apps/web/src/features/contracts/core/packet.ts`.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use strum::{AsRefStr, Display, EnumString};
use utoipa::ToSchema;
use uuid::Uuid;

/// Longest signature or initials image a signer may adopt, as a data URL.
pub const MAX_MARK_LENGTH: usize = 400_000;
/// Days a packet stays open for signing unless the sender says otherwise.
pub const DEFAULT_EXPIRATION_DAYS: u16 = 30;
/// Days between reminders unless the sender says otherwise.
pub const DEFAULT_REMINDER_DAYS: u16 = 3;

/// A signing packet.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema,
)]
#[serde(transparent)]
#[schema(as = ContractPacketId)]
pub struct PacketId(pub Uuid);

/// A PDF stored for a packet.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema,
)]
#[serde(transparent)]
#[schema(as = ContractDocumentId)]
pub struct DocumentId(pub Uuid);

/// A Contracts database: a named collection of packets.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema,
)]
#[serde(transparent)]
#[schema(as = ContractDatabaseId)]
pub struct DatabaseId(pub Uuid);

/// A recipient within one packet.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema,
)]
#[serde(transparent)]
#[schema(as = ContractRecipientId)]
pub struct RecipientId(pub Uuid);

/// A field placed on a packet's document.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema,
)]
#[serde(transparent)]
#[schema(as = ContractFieldId)]
pub struct FieldId(pub Uuid);

/// One entry of a packet's audit log.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema,
)]
#[serde(transparent)]
#[schema(as = ContractEventId)]
pub struct EventId(pub Uuid);

/// One grant of signing access to a recipient. It is public: the certificate
/// names it. The secrets that open the packet are stored apart, hashed.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema,
)]
#[serde(transparent)]
#[schema(as = ContractAccessId)]
pub struct AccessId(pub Uuid);

impl PacketId {
    /// A new id, ordered by creation time.
    pub fn generate() -> Self {
        Self(Uuid::now_v7())
    }
}

impl DocumentId {
    /// A new id, ordered by creation time.
    pub fn generate() -> Self {
        Self(Uuid::now_v7())
    }
}

impl DatabaseId {
    /// A new id, ordered by creation time.
    pub fn generate() -> Self {
        Self(Uuid::now_v7())
    }
}

impl RecipientId {
    /// A new id, ordered by creation time.
    pub fn generate() -> Self {
        Self(Uuid::now_v7())
    }
}

impl FieldId {
    /// A new id, ordered by creation time.
    pub fn generate() -> Self {
        Self(Uuid::now_v7())
    }
}

impl EventId {
    /// A new id, ordered by creation time.
    pub fn generate() -> Self {
        Self(Uuid::now_v7())
    }
}

impl AccessId {
    /// A new id, ordered by creation time.
    pub fn generate() -> Self {
        Self(Uuid::now_v7())
    }
}

/// Where a packet is in its life. Derived by `status::packet_status`, never stored.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    ToSchema,
    Display,
    AsRefStr,
    EnumString,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
#[schema(as = ContractPacketStatus)]
pub enum PacketStatus {
    /// Not sent yet.
    Draft,
    /// Out for signature; nobody has signed.
    Sent,
    /// Some signers have signed.
    PartiallySigned,
    /// Every signer has signed, or the sender marked it signed offline.
    Signed,
    /// A signer declined.
    Declined,
    /// The sender withdrew it.
    Voided,
    /// The signing window closed first.
    Expired,
}

/// Parallel invites every signer at once; sequential invites them in list order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ContractSigningOrder)]
pub enum SigningOrder {
    /// Every signer is invited at once.
    Parallel,
    /// Each signer is invited after the one before them has signed.
    Sequential,
}

/// What a recipient does with the packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ContractRecipientRole)]
pub enum RecipientRole {
    /// Completes fields and signs.
    Signer,
    /// Receives the completed packet without signing.
    Copy,
}

/// What a placed field collects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ContractFieldKind)]
pub enum FieldKind {
    /// The signer's adopted signature.
    Signature,
    /// The signer's adopted initials.
    Initials,
    /// The day the signer signed, filled for them.
    DateSigned,
    /// The signer's name, filled for them.
    FullName,
    /// The signer's email, filled for them.
    Email,
    /// Text the signer types.
    Text,
    /// A box the signer ticks.
    Checkbox,
}

/// A handwriting face a typed signature is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = ContractSignatureStyle)]
pub enum SignatureStyle {
    /// The first script face.
    #[serde(rename = "script-1")]
    Script1,
    /// The second script face.
    #[serde(rename = "script-2")]
    Script2,
    /// The third script face.
    #[serde(rename = "script-3")]
    Script3,
}

/// How a recipient chose to render their signature or initials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schema(as = ContractAdoptedSignature)]
pub enum AdoptedSignature {
    /// Typed text drawn in a script face.
    Typed {
        /// The text the signer typed.
        text: String,
        /// The face it is drawn in.
        style: SignatureStyle,
    },
    /// Drawn by hand.
    Drawn {
        /// The drawing as an image data URL.
        #[serde(rename = "dataUrl")]
        data_url: String,
    },
    /// An uploaded image.
    Image {
        /// The image as a data URL.
        #[serde(rename = "dataUrl")]
        data_url: String,
    },
}

/// Where the sender got a document.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    ToSchema,
    Display,
    AsRefStr,
    EnumString,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
#[schema(as = ContractDocumentSource)]
pub enum DocumentSource {
    /// A document already in the sender's Drive.
    Drive,
    /// A file uploaded for this packet.
    Upload,
}

/// A format a document was converted from before placement.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    ToSchema,
    Display,
    AsRefStr,
    EnumString,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
#[schema(as = ContractConvertedFrom)]
pub enum ConvertedFrom {
    /// A Word document.
    Docx,
}

/// A PDF in a packet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractPacketDocument)]
pub struct PacketDocument {
    /// The stored document.
    pub id: DocumentId,
    /// Its name, as recipients see it.
    pub name: String,
    /// How many pages it has.
    pub page_count: u32,
    /// Where the sender got it.
    pub source: DocumentSource,
    /// Set when the PDF was produced from another format before placement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub converted_from: Option<ConvertedFrom>,
    /// SHA-256 of the PDF bytes placed and signed, in hex.
    pub sha256: String,
}

/// An active grant of signing access. A recipient without one cannot open the packet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractRecipientAccess)]
pub struct RecipientAccess {
    /// The grant's public id.
    pub token_id: AccessId,
    /// When it was granted.
    pub issued_at: DateTime<Utc>,
}

/// Someone a packet is sent to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractRecipient)]
pub struct Recipient {
    /// The recipient within this packet.
    pub id: RecipientId,
    /// Their name.
    pub name: String,
    /// Where their links are sent.
    pub email: String,
    /// What they do with the packet.
    pub role: RecipientRole,
    /// The sender signing their own packet, such as a countersigner.
    pub is_sender: bool,
    /// Their active signing access, if it is their turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access: Option<RecipientAccess>,
    /// When they first opened the packet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewed_at: Option<DateTime<Utc>>,
    /// When they agreed to sign electronically.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disclosure_accepted_at: Option<DateTime<Utc>>,
    /// When they signed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signed_at: Option<DateTime<Utc>>,
    /// When they declined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declined_at: Option<DateTime<Utc>>,
    /// Why they declined, in their words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decline_reason: Option<String>,
    /// The signature they adopted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<AdoptedSignature>,
    /// The initials they adopted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initials: Option<AdoptedSignature>,
    /// The browser they last acted from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
    /// The network address they last acted from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ip_address: Option<String>,
}

/// A field's box as fractions of its page.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractFieldBox)]
pub struct FieldBox {
    /// Left edge, from 0 to 1.
    pub x_pct: f64,
    /// Top edge, from 0 to 1.
    pub y_pct: f64,
    /// Width, from 0 to 1.
    pub width_pct: f64,
    /// Height, from 0 to 1.
    pub height_pct: f64,
}

/// What a signer entered in a field: text, or a checkbox's state. The wire
/// shape is the bare value, as the web app's packet model has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(untagged)]
#[schema(as = ContractFieldValue)]
pub enum FieldValue {
    /// A checkbox's state.
    Checked(bool),
    /// Text.
    Text(String),
}

/// A field placed on a page for one recipient.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractPacketField)]
pub struct PacketField {
    /// The field.
    pub id: FieldId,
    /// The document it is on.
    pub document_id: DocumentId,
    /// Zero-based page index within the document.
    pub page: u32,
    /// Who completes it.
    pub recipient_id: RecipientId,
    /// What it collects.
    pub kind: FieldKind,
    /// Whether signing waits for it.
    pub required: bool,
    /// Where it sits on the page.
    #[serde(rename = "box")]
    pub area: FieldBox,
    /// What the signer entered. Signature and initials fields show the
    /// recipient's adopted mark instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<FieldValue>,
}

/// What happened, for routines and for the audit log.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    ToSchema,
    Display,
    AsRefStr,
    EnumString,
)]
#[schema(as = ContractEventType)]
pub enum EventType {
    /// The packet was created.
    #[serde(rename = "contract.created")]
    #[strum(serialize = "contract.created")]
    Created,
    /// A signer was invited.
    #[serde(rename = "contract.sent")]
    #[strum(serialize = "contract.sent")]
    Sent,
    /// A recipient opened the packet.
    #[serde(rename = "contract.viewed")]
    #[strum(serialize = "contract.viewed")]
    Viewed,
    /// A signer signed.
    #[serde(rename = "contract.signed_by_recipient")]
    #[strum(serialize = "contract.signed_by_recipient")]
    SignedByRecipient,
    /// Every signer has signed.
    #[serde(rename = "contract.completed")]
    #[strum(serialize = "contract.completed")]
    Completed,
    /// A signer declined.
    #[serde(rename = "contract.declined")]
    #[strum(serialize = "contract.declined")]
    Declined,
    /// The sender voided the packet.
    #[serde(rename = "contract.voided")]
    #[strum(serialize = "contract.voided")]
    Voided,
    /// The signing window closed.
    #[serde(rename = "contract.expired")]
    #[strum(serialize = "contract.expired")]
    Expired,
    /// A signer agreed to sign electronically.
    #[serde(rename = "audit.disclosure_accepted")]
    #[strum(serialize = "audit.disclosure_accepted")]
    DisclosureAccepted,
    /// Pending signers were reminded.
    #[serde(rename = "audit.reminder_sent")]
    #[strum(serialize = "audit.reminder_sent")]
    ReminderSent,
    /// A document was replaced and signing started over.
    #[serde(rename = "audit.documents_replaced")]
    #[strum(serialize = "audit.documents_replaced")]
    DocumentsReplaced,
    /// Another packet was merged into this one.
    #[serde(rename = "audit.packets_merged")]
    #[strum(serialize = "audit.packets_merged")]
    PacketsMerged,
    /// The sender set the status by hand.
    #[serde(rename = "audit.status_overridden")]
    #[strum(serialize = "audit.status_overridden")]
    StatusOverridden,
    /// The sender took a signing link for a signer, to pass on themselves.
    #[serde(rename = "audit.link_issued")]
    #[strum(serialize = "audit.link_issued")]
    LinkIssued,
    /// Mail to a recipient could not be delivered.
    #[serde(rename = "audit.mail_undelivered")]
    #[strum(serialize = "audit.mail_undelivered")]
    MailUndelivered,
}

/// One entry of a packet's audit log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractPacketEvent)]
pub struct PacketEvent {
    /// The entry.
    pub id: EventId,
    /// What happened.
    #[serde(rename = "type")]
    pub kind: EventType,
    /// When it happened.
    pub at: DateTime<Utc>,
    /// Display name of the person or system that caused it.
    pub actor: String,
    /// The recipient it concerns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipient_id: Option<RecipientId>,
    /// A detail, such as a reason or the id of the access granted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Digest of the documents and field values after this event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_hash: Option<String>,
    /// Chained digest of this event and the one before it. Set when sealed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
}

/// The status a sender may set by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ContractOverrideStatus)]
pub enum OverrideStatus {
    /// Signed outside Macro.
    Signed,
}

/// Why a status was set by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ContractOverrideTag)]
pub enum OverrideTag {
    /// Signed on paper or in another tool.
    Offline,
}

/// A status the sender set by hand, recorded with an audit tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractStatusOverride)]
pub struct StatusOverride {
    /// The status that was set.
    pub status: OverrideStatus,
    /// Why.
    pub tag: OverrideTag,
    /// Display name of who set it.
    pub by: String,
    /// When.
    pub at: DateTime<Utc>,
}

/// Who a packet belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractPacketOwner)]
pub struct PacketOwner {
    /// Their Macro user id.
    pub id: String,
    /// Their display name.
    pub name: String,
}

/// A recipient of a packet that was merged away, kept so its log still reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractMergedRecipient)]
pub struct MergedRecipient {
    /// The recipient within the merged packet.
    pub id: RecipientId,
    /// Their name.
    pub name: String,
}

/// A packet that was merged into another, with the log it had, kept whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractMergedPacket)]
pub struct MergedPacket {
    /// The packet that was merged in.
    pub id: PacketId,
    /// Its title.
    pub title: String,
    /// When it was merged.
    pub merged_at: DateTime<Utc>,
    /// Who its events refer to.
    pub recipients: Vec<MergedRecipient>,
    /// Its audit log.
    pub events: Vec<PacketEvent>,
}

/// A signing packet: documents, the people they go to, and what has happened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractPacket)]
pub struct Packet {
    /// The packet.
    pub id: PacketId,
    /// Its title, as recipients see it.
    pub title: String,
    /// Who sent it.
    pub owner: PacketOwner,
    /// The PDFs to sign.
    pub documents: Vec<PacketDocument>,
    /// Who it goes to. Signers sign in this order when the order is sequential.
    pub recipients: Vec<Recipient>,
    /// The fields placed on its documents.
    pub fields: Vec<PacketField>,
    /// Whether signers are invited together or one after another.
    pub signing_order: SigningOrder,
    /// The Contracts databases it lives in; never empty.
    pub database_ids: Vec<DatabaseId>,
    /// The company it concerns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub company: Option<String>,
    /// Days it stays open for signing once sent.
    pub expiration_days: u16,
    /// Days between reminders to pending signers, or none.
    pub reminder_days: Option<u16>,
    /// When it was created.
    pub created_at: DateTime<Utc>,
    /// When it was sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_at: Option<DateTime<Utc>>,
    /// When its signing window closes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<DateTime<Utc>>,
    /// When the last signer signed, or it was marked signed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<DateTime<Utc>>,
    /// When its expiry was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expired_at: Option<DateTime<Utc>>,
    /// When the sender voided it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voided_at: Option<DateTime<Utc>>,
    /// Why the sender voided it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub void_reason: Option<String>,
    /// When pending signers were last reminded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_reminder_at: Option<DateTime<Utc>>,
    /// A status the sender set by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_override: Option<StatusOverride>,
    /// Its audit log, oldest first.
    pub events: Vec<PacketEvent>,
    /// Packets merged into this one, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merged: Vec<MergedPacket>,
}

impl Packet {
    /// The recipients who sign, in signing order.
    pub fn signers(&self) -> impl Iterator<Item = &Recipient> {
        self.recipients
            .iter()
            .filter(|recipient| recipient.role == RecipientRole::Signer)
    }

    /// The recipient with this id.
    pub fn recipient(&self, id: RecipientId) -> Option<&Recipient> {
        self.recipients.iter().find(|recipient| recipient.id == id)
    }
}

/// Accent a Contracts database shows beside its name.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    ToSchema,
    Display,
    AsRefStr,
    EnumString,
    strum::EnumIter,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
#[schema(as = ContractDatabaseColor)]
pub enum DatabaseColor {
    /// Green.
    Green,
    /// Violet.
    Violet,
    /// Amber.
    Amber,
    /// Cyan.
    Cyan,
    /// Blue.
    Blue,
    /// Pink.
    Pink,
}

/// A Contracts database: a named collection of packet records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ContractDatabase {
    /// The database.
    pub id: DatabaseId,
    /// Its name.
    pub name: String,
    /// Its accent.
    pub color: DatabaseColor,
}

/// Someone to send a new packet to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractDraftRecipient)]
pub struct DraftRecipient {
    /// The id fields will refer to them by.
    pub id: RecipientId,
    /// Their name.
    pub name: String,
    /// Where their links are sent.
    pub email: String,
    /// What they do with the packet.
    pub role: RecipientRole,
    /// Ignored. The server marks the recipient whose address is the sender's
    /// own; a caller cannot choose who that is.
    #[serde(default)]
    pub is_sender: bool,
}

/// What a sender supplies to start a packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftInput {
    /// The packet's title.
    pub title: String,
    /// Who is sending it.
    pub owner: PacketOwner,
    /// The PDFs to sign, already stored.
    pub documents: Vec<PacketDocument>,
    /// Who it goes to.
    pub recipients: Vec<DraftRecipient>,
    /// Whether signers are invited together or one after another.
    pub signing_order: SigningOrder,
    /// The Contracts databases it lives in.
    pub database_ids: Vec<DatabaseId>,
    /// The company it concerns.
    pub company: Option<String>,
    /// Days it stays open for signing once sent.
    pub expiration_days: u16,
    /// Days between reminders, or none.
    pub reminder_days: Option<u16>,
}

/// What a signer submits to sign.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractSigningInput)]
pub struct SigningInput {
    /// The signature they adopt.
    pub signature: AdoptedSignature,
    /// The initials they adopt.
    pub initials: AdoptedSignature,
    /// What they entered, keyed by field.
    pub values: BTreeMap<FieldId, FieldValue>,
}

/// Where a recipient acted from, recorded for the certificate.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClientTrace {
    /// The browser's user agent.
    pub user_agent: Option<String>,
    /// The network address the request came from.
    pub ip_address: Option<String>,
}

/// Why a packet transition was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PacketError {
    /// Only a draft can be changed this way.
    #[error("the packet has already been sent")]
    NotDraft,
    /// Only a packet out for signature can be changed this way.
    #[error("the packet is not out for signature")]
    NotInFlight,
    /// The packet is missing documents, signers, or a signature field for a signer.
    #[error("the packet is not ready to send")]
    CannotSend,
    /// These two packets cannot be merged.
    #[error("these packets cannot be merged")]
    CannotMerge,
    /// Every packet lives in at least one database.
    #[error("the packet needs a database")]
    NoDatabase,
    /// The recipient cannot act on the packet now.
    #[error("it is not this recipient's turn")]
    NotYourTurn,
    /// The signer has not agreed to sign electronically.
    #[error("the disclosure has not been accepted")]
    DisclosureRequired,
    /// The change would leave a signer with nowhere to sign.
    #[error("a signer would have nowhere to sign")]
    SignatureFieldLost,
    /// The signature or initials are blank.
    #[error("the signature is missing")]
    SignatureMissing,
    /// The signature or initials image is too large.
    #[error("the signature image is too large")]
    SignatureTooLarge,
    /// A field refers to a document, page, or recipient the packet lacks.
    #[error("a field is not on the packet")]
    FieldsMisplaced,
    /// Required fields are still empty.
    #[error("required fields are incomplete")]
    FieldsIncomplete {
        /// The fields still to complete.
        field_ids: Vec<FieldId>,
    },
    /// The recipient is not on the packet.
    #[error("the recipient is not on the packet")]
    UnknownRecipient,
    /// The input breaks a limit, such as a title that is too long.
    #[error("{0}")]
    Invalid(&'static str),
}
