use super::models::*;
use activity_core::{ActionTag, timeline::TimelineSelection};
use channel_sender::ChannelSender;
use chrono::{DateTime, Utc};
use message_id::MessageId;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Message use-case failure.
#[derive(Debug, thiserror::Error)]
pub enum MessageError {
    /// Parent, message, or thread does not exist or is deleted.
    #[error("message or parent not found")]
    NotFound,
    /// Caller lacks the required capability or ownership.
    #[error("not authorized for this message operation")]
    Forbidden,
    /// Invalid thread relation or anchor.
    #[error("{0}")]
    Invalid(&'static str),
    /// A client-supplied message id is already taken.
    #[error("message id already exists")]
    Conflict,
    /// Parent admission or its counter guard rejected this write before commit.
    #[error("conversation is busy; retry the request")]
    Contended(rootcause::Report),
    /// Persistence or delivery failed.
    #[error("message operation failed: {0}")]
    Repository(rootcause::Report),
}

/// Cursor for a chronological parent timeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MessageCursor {
    /// Last message creation time or activity occurrence time.
    pub created_at: DateTime<Utc>,
    /// Last entry UUID, used to break timestamp ties across both sources.
    pub id: Uuid,
}

/// Direction through a parent timeline, retaining channel cursor semantics.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum MessageDirection {
    /// Most recent first, or older than the cursor.
    #[default]
    Older,
    /// Newer than the cursor.
    Newer,
}

/// Root selection shared by channel timelines and document discussions.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MessageTimelineQuery {
    /// Stable creation-time and UUID cursor.
    pub cursor: Option<MessageCursor>,
    /// Which side of the cursor to fetch.
    #[serde(default)]
    pub direction: MessageDirection,
    /// Center on the root containing this message.
    pub around: Option<Uuid>,
    /// Restrict roots to this set, for selected source threads.
    #[serde(default)]
    pub ids: Vec<Uuid>,
    /// Select anchored or unanchored roots; absent includes both.
    pub anchored: Option<bool>,
    /// Include whole-thread tombstones when reconciling persisted document marks.
    #[serde(default)]
    pub include_deleted_threads: bool,
    /// Include roots or live replies created at or after this time.
    pub activity_after: Option<DateTime<Utc>>,
    /// Include roots or live replies created before this time.
    pub activity_before: Option<DateTime<Utc>>,
    /// Page size, clamped by the application to 1..=100.
    pub limit: Option<u16>,
}

pub use super::models::{MessageListItem, MessageThreadPreview};

/// Bidirectional, bounded timeline page, ordered newest root first.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MessagePage {
    /// Root messages with bounded previews.
    pub items: Vec<MessageListItem>,
    /// Continue to older roots.
    pub next_cursor: Option<MessageCursor>,
    /// Continue to newer roots.
    pub previous_cursor: Option<MessageCursor>,
}

/// Position in a thread's imported-first reply order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageReplyCursor {
    /// Historical reply position; ordinary replies sort after imported replies.
    pub import_order: Option<i64>,
    /// Reply creation time, breaking ties in historical position.
    pub created_at: DateTime<Utc>,
    /// Reply UUID, breaking timestamp ties.
    pub id: Uuid,
}

impl MessageReplyCursor {
    /// The stable position of a hydrated reply.
    pub fn from_message(message: &Message) -> Self {
        Self {
            import_order: message.import_order,
            created_at: message.created_at,
            id: message.id,
        }
    }
}

/// Bounded selection within a single thread, in reply display order.
#[derive(Debug, Clone)]
pub struct MessageThreadQuery {
    /// Exclusive position before or after which to read.
    pub cursor: Option<MessageReplyCursor>,
    /// Older reads preceding replies; newer reads following replies.
    pub direction: MessageDirection,
    /// Center the window on a live reply in this thread.
    pub around: Option<Uuid>,
    /// Page size, clamped by the application to 1..=100.
    pub limit: Option<u16>,
}

impl Default for MessageThreadQuery {
    fn default() -> Self {
        Self {
            cursor: None,
            direction: MessageDirection::Newer,
            around: None,
            limit: None,
        }
    }
}

/// A bounded thread window with the same root and live replies as a full read.
#[derive(Debug, Clone)]
pub struct MessageThreadPage {
    /// Root, state, counts, and oldest three live replies.
    pub root: MessageListItem,
    /// Live replies in imported-first, oldest-first display order.
    pub replies: Vec<Message>,
    /// Continue to replies preceding this window.
    pub next_cursor: Option<MessageReplyCursor>,
    /// Continue to replies following this window.
    pub previous_cursor: Option<MessageReplyCursor>,
    /// Call lifecycle when the root represents a call.
    pub call: Option<CallEntryStatus>,
}

/// One message as a single-message read answers it.
#[derive(Debug, Clone)]
pub enum MessageRead {
    /// A reply, which carries no thread of its own.
    Reply(Box<Message>),
    /// A root with its thread state, preview and call status.
    Root(MessageTimelineEntry),
}

/// One chronological entry in a parent's timeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum MessageTimelineEntry {
    /// A root message with its bounded thread preview.
    Message {
        /// The message and thread state.
        message: Box<MessageListItem>,
    },
    /// A recorded fact about the parent, such as a rename or a finished call.
    Activity {
        /// The recorded activity.
        activity: activity_core::timeline::TimelineActivity,
    },
    /// A channel call and its thread. The root message's id is the call id.
    Call {
        /// The call's root message, its thread state and its reply preview.
        message: Box<MessageListItem>,
        /// Where the call is in its life.
        status: CallEntryStatus,
    },
}

/// A channel call's life, as its timeline row shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum CallEntryStatus {
    /// The call has not ended.
    Live,
    /// The call ended.
    Ended {
        /// When it ended.
        ended_at: DateTime<Utc>,
        /// How long it lasted.
        duration_ms: i64,
    },
    /// The call's record was deleted; its discussion stays in the channel.
    RecordDeleted,
}

/// What a channel call's record says about the thread that belongs to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallThreadFacts {
    /// Channel holding the thread.
    pub channel_id: Uuid,
    /// The caller, who is the root's sender.
    pub created_by: String,
}

impl MessageTimelineEntry {
    /// Position on the `(timestamp, id)` keyset shared by both kinds.
    pub fn position(&self) -> (DateTime<Utc>, Uuid) {
        match self {
            Self::Message { message } | Self::Call { message, .. } => {
                (message.message.created_at, message.message.id)
            }
            Self::Activity { activity } => (activity.occurred_at, activity.id),
        }
    }

    /// Continue reading on either side of this entry.
    pub fn cursor(&self) -> MessageCursor {
        let (created_at, id) = self.position();
        MessageCursor { created_at, id }
    }
}

/// A bounded, newest-first window of a parent's messages and activity, ordered
/// by the server on one `(timestamp, id)` keyset.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MessageTimelinePage {
    /// Messages and activity, newest first.
    pub entries: Vec<MessageTimelineEntry>,
    /// Continue to older entries.
    pub next_cursor: Option<MessageCursor>,
    /// Continue to newer entries.
    pub previous_cursor: Option<MessageCursor>,
}

impl From<MessagePage> for MessageTimelinePage {
    fn from(page: MessagePage) -> Self {
        Self {
            entries: page
                .items
                .into_iter()
                .map(|message| MessageTimelineEntry::Message {
                    message: Box::new(message),
                })
                .collect(),
            next_cursor: page.next_cursor,
            previous_cursor: page.previous_cursor,
        }
    }
}

/// Authenticated create command; attribution fields are never client controlled.
#[derive(Debug, Clone)]
pub struct CreateMessage {
    /// Append to this canonical thread, creating its first message atomically when absent.
    /// Its root identity is server-owned and overrides the first message's client id.
    pub canonical_root_id: Option<Uuid>,
    /// Parent with verified actor access.
    pub parent: MessageParent,
    /// Verified actor.
    pub actor: ChannelSender<'static>,
    /// Server-verified guest display name; absent for account authors.
    pub guest_name: Option<String>,
    /// What this message is. Only the server's call root path sets anything
    /// other than [`MessageKind::Message`].
    pub kind: MessageKind,
    /// User who triggered a bot message, if applicable.
    pub triggered_by: Option<String>,
    /// Label of the client the user triggered it through, if any.
    pub triggered_via: Option<String>,
    /// Parsed message input.
    pub input: PostMessage,
}

/// Normalized content and reference update passed to persistence.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct EditMessage {
    /// A bot may publish its final answer by editing a silent placeholder.
    #[serde(skip)]
    #[cfg_attr(feature = "schema", schema(ignore))]
    pub notification_policy: PatchMessageNotificationPolicy,
    /// Replacement body.
    pub content: String,
    /// Complete replacement mention set.
    #[serde(default)]
    pub mentions: Vec<SimpleMention>,
    /// Replacement attachments; absent leaves attachments unchanged.
    pub attachments: Option<Vec<NewAttachment>>,
    /// Client mutation nonce.
    pub nonce: Option<String>,
}

/// Attachment changes interpreted by the common command boundary.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum AttachmentChange {
    /// Keep current attachments.
    #[default]
    Preserve,
    /// Replace all attachments.
    Replace(Vec<NewAttachment>),
    /// Remove stored attachment identities and append new references.
    Delta {
        /// Existing attachment UUIDs to remove.
        remove: Vec<Uuid>,
        /// New attachments to append.
        add: Vec<NewAttachment>,
    },
    /// `Delta` for callers that replay an edit until they hear an answer: an
    /// added entity the message already holds is not attached a second time.
    DeltaOnce {
        /// Existing attachment UUIDs to remove.
        remove: Vec<Uuid>,
        /// New attachments to append unless already held.
        add: Vec<NewAttachment>,
    },
}

/// Partial updates share the same authorship, reference, and delivery rules as edits.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MessagePatch {
    /// Replacement body; absent preserves current content.
    pub content: Option<String>,
    /// Replacement authored mentions; absent preserves current mentions.
    pub mentions: Option<Vec<SimpleMention>>,
    /// Attachment change, without adapter-side message reads.
    #[serde(default)]
    pub attachments: AttachmentChange,
    /// Client mutation nonce.
    pub nonce: Option<String>,
    /// Trusted notification behavior.
    #[serde(skip)]
    #[cfg_attr(feature = "schema", schema(ignore))]
    pub notification_policy: PatchMessageNotificationPolicy,
}
/// A committed message or thread change sent to delivery adapters.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MessageEvent {
    /// Committed channel change position; absent for other parents and typing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<i64>,
    /// Changed parent, used for subscriptions and cache invalidation.
    pub parent: MessageParent,
    /// User or bot who initiated the operation.
    pub actor: String,
    /// Mutation nonce for optimistic reconciliation.
    pub nonce: Option<String>,
    /// Persisted change.
    pub change: MessageChange,
}

/// Kind of message change; notification policy only runs for posted messages.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum MessageChange {
    /// A message was posted.
    Posted {
        /// Trusted notification policy carried with the committed change.
        notification_policy: PostMessageNotificationPolicy,
        /// Persisted message.
        message: Message,
        /// Mentions included in this post.
        mentions: Vec<SimpleMention>,
    },
    /// Message content and references were edited.
    Edited {
        /// Trusted notification policy for the edited content.
        notification_policy: PatchMessageNotificationPolicy,
        /// Persisted replacement message.
        message: Message,
        /// Complete replacement mention set.
        mentions: Vec<SimpleMention>,
        /// Attachment identities before the edit, for channel change delivery.
        previous_attachments: Vec<MessageAttachment>,
    },
    /// One message was tombstoned; its thread may remain live.
    MessageDeleted {
        /// Persisted tombstone.
        message: Message,
    },
    /// The authenticated actor added or removed a reaction.
    ReactionChanged {
        /// Persisted message.
        message: Message,
        /// Emoji whose membership changed.
        emoji: String,
        /// Whether the reaction was added (`true`) or removed (`false`).
        added: bool,
    },
    /// A channel call's thread root was created. It stands for the call, so it
    /// reaches viewers and moves the channel up without any of what a post
    /// causes: no notifications, agents, routines, webhooks or search documents.
    CallRootPosted {
        /// Persisted root.
        message: Message,
    },
    /// Thread resolution, placement, or deletion changed.
    ThreadUpdated {
        /// Persisted thread state.
        state: ThreadState,
    },
    /// Transient typing indication.
    Typing {
        /// Root being replied to, or no root for the parent composer.
        thread_id: Option<Uuid>,
        /// Whether the user is currently typing.
        active: bool,
        /// Present when an agent session is typing through the bot that
        /// speaks for it. Names the session, so a viewer who can read it can
        /// show the turn live in place of the bare indicator.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<AgentTyping>,
    },
}

/// An agent session typing through its bot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct AgentTyping {
    /// The session whose turn the bot is speaking for.
    pub session_id: Uuid,
    /// What the agent is doing. Deliberately coarse: a typing event reaches
    /// everyone in the conversation, and which tool runs on what is for
    /// viewers who can read the session itself.
    pub phase: AgentTypingPhase,
}

/// What a typing agent is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum AgentTypingPhase {
    /// Working out what to do, or between steps.
    Thinking,
    /// Writing a reply.
    Writing,
    /// Using a tool.
    Working,
    /// Waiting on someone to answer a question or approve an action.
    Waiting,
}

impl MessageEvent {
    /// A posted message or finalized bot reply to evaluate for agent triggers,
    /// explicit or implicit. Streaming and ordinary edits must never wake an
    /// agent.
    pub fn agent_trigger(&self) -> Option<super::events::MessagePostedMetadata> {
        let (message, mentions) = match &self.change {
            MessageChange::Posted {
                message, mentions, ..
            } => (message, mentions),
            MessageChange::Edited {
                message,
                mentions,
                notification_policy: PatchMessageNotificationPolicy::NotifyAsPostedMessage,
                ..
            } if message.sender_id.as_bot().is_some()
                && self.actor == message.sender_id.as_ref() =>
            {
                (message, mentions)
            }
            _ => return None,
        };
        Some(super::events::MessagePostedMetadata::from_message(
            message,
            mentions.clone(),
        ))
    }
}

/// A message as a repeatable write answers with it.
#[derive(Debug, Clone)]
pub struct WrittenMessage {
    /// The written message, or the stored one when nothing was left to write.
    pub message: Message,
    /// A position in the channel's changes that `message` includes everything
    /// up to: the one the write committed, or the channel's own from before
    /// the stored message was read. Absent for parents without a change log.
    pub seq: Option<i64>,
}

/// Persisted reaction state and whether this operation changed membership.
pub struct ReactionResult {
    /// Committed channel position, absent for unchanged reactions or other parents.
    pub seq: Option<i64>,
    /// Current message, including its reactions.
    pub message: Message,
    /// False for an idempotent add or remove that changed no rows.
    pub changed: bool,
}

/// Persistence boundary. Implementations enforce parent/thread integrity atomically.
pub trait MessageRepository: Send + Sync + 'static {
    /// Profile display names for account senders in a guest-visible thread.
    fn account_display_names(
        &self,
        sender_ids: &[String],
    ) -> impl Future<Output = Result<HashMap<String, String>, MessageError>> + Send;
    /// Whether the parent still exists and permits messaging lifecycle-wise.
    fn parent_exists(
        &self,
        parent: &MessageParent,
    ) -> impl Future<Output = Result<bool, MessageError>> + Send;
    /// The channel thread a call owns, when its discussion is one.
    fn call_thread_facts(
        &self,
        call_id: Uuid,
    ) -> impl Future<Output = Result<Option<CallThreadFacts>, MessageError>> + Send;
    /// Each call's life, for those whose record still exists.
    fn call_entry_statuses(
        &self,
        call_ids: &[Uuid],
    ) -> impl Future<Output = Result<HashMap<Uuid, CallEntryStatus>, MessageError>> + Send;
    /// File type of a live document, for document-specific anchor validation.
    fn document_file_type(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<String>, MessageError>> + Send;
    /// Read a message belonging to the specified parent, including root tombstones.
    fn get(
        &self,
        parent: &MessageParent,
        id: MessageId,
    ) -> impl Future<Output = Result<Option<Message>, MessageError>> + Send;
    /// Recover a call submission within its authorized parent and original sender.
    /// Includes tombstones so retries never recreate deleted content.
    fn get_by_client_message_id(
        &self,
        parent: &MessageParent,
        actor: &ChannelSender<'_>,
        client_message_id: Uuid,
    ) -> impl Future<Output = Result<Option<Message>, MessageError>> + Send;
    /// Read thread state; returns deleted state so callers can reject writes.
    fn thread(
        &self,
        parent: &MessageParent,
        root_id: Uuid,
    ) -> impl Future<Output = Result<Option<ThreadState>, MessageError>> + Send;
    /// Ordered live replies for a root within its parent.
    fn replies(
        &self,
        parent: &MessageParent,
        root_id: Uuid,
    ) -> impl Future<Output = Result<Vec<Message>, MessageError>> + Send;
    /// Hydrate a root and its thread context, including thread tombstones.
    fn root(
        &self,
        parent: &MessageParent,
        root_id: Uuid,
    ) -> impl Future<Output = Result<Option<MessageListItem>, MessageError>> + Send;
    /// Read a bounded window of live replies and its root context.
    fn thread_page(
        &self,
        parent: &MessageParent,
        root_id: Uuid,
        query: MessageThreadQuery,
    ) -> impl Future<Output = Result<MessageThreadPage, MessageError>> + Send;
    /// Live messages before a prompt, in chronological order. Discussion context
    /// stays within the prompt's thread; channel context includes the timeline.
    fn preceding(
        &self,
        parent: &MessageParent,
        message_id: MessageId,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<Message>, MessageError>> + Send;
    /// Read a bounded root page with reply previews under indexable parent predicates.
    fn timeline(
        &self,
        parent: &MessageParent,
        query: MessageTimelineQuery,
    ) -> impl Future<Output = Result<MessagePage, MessageError>> + Send;

    /// Current committed position of a channel, or zero before its first change.
    fn channel_seq(
        &self,
        channel_id: Uuid,
    ) -> impl Future<Output = Result<i64, MessageError>> + Send;
    /// Read the counter, retention floor, and bounded changes in one snapshot.
    fn channel_change_log(
        &self,
        channel_id: Uuid,
        after: i64,
    ) -> impl Future<Output = Result<super::changes::ChannelChangeLog, MessageError>> + Send;
    /// Hydrate current messages and the roots of changed replies.
    fn load_channel_message_changes(
        &self,
        channel_id: Uuid,
        ids: &[Uuid],
    ) -> impl Future<Output = Result<Vec<super::changes::ChannelMessageChange>, MessageError>> + Send;

    /// Atomically create a message, its initial references, and any new thread state.
    fn create(
        &self,
        command: CreateMessage,
    ) -> impl Future<Output = Result<(Message, Option<i64>), MessageError>> + Send;
    /// Replace content and references atomically.
    fn edit(
        &self,
        parent: &MessageParent,
        id: MessageId,
        command: EditMessage,
    ) -> impl Future<Output = Result<(Message, Option<i64>), MessageError>> + Send;
    /// Tombstone a single message, preserving its replies and anchor.
    fn delete(
        &self,
        parent: &MessageParent,
        id: MessageId,
    ) -> impl Future<Output = Result<(Message, Option<i64>), MessageError>> + Send;
    /// Add or remove the caller's reaction and report whether membership changed.
    fn react(
        &self,
        parent: &MessageParent,
        id: MessageId,
        user_id: &str,
        emoji: &str,
        add: bool,
    ) -> impl Future<Output = Result<ReactionResult, MessageError>> + Send;
    /// Apply authorized thread resolution or Markdown anchor detachment.
    fn patch_thread(
        &self,
        parent: &MessageParent,
        root_id: Uuid,
        patch: ThreadPatch,
    ) -> impl Future<Output = Result<(ThreadState, Option<i64>), MessageError>> + Send;
    /// Delete a discussion and clean up comment-only anchors, preserving standalone highlights.
    fn delete_thread(
        &self,
        parent: &MessageParent,
        root_id: Uuid,
    ) -> impl Future<Output = Result<(ThreadState, Option<i64>), MessageError>> + Send;
    /// Resolve an immutable old comment or thread id within its authorized parent.
    fn resolve_legacy(
        &self,
        parent: &MessageParent,
        id: i64,
        is_thread: bool,
    ) -> impl Future<Output = Result<Option<Uuid>, MessageError>> + Send;
    /// The parent a live message belongs to; `None` once it is deleted. Grants
    /// nothing: it only tells an id-addressed adapter which parent receipt to mint.
    fn parent_of(
        &self,
        _id: MessageId,
    ) -> impl Future<Output = Result<Option<MessageParent>, MessageError>> + Send {
        async { Ok(None) }
    }
}

/// Read-only message targets. Returned identities are not authorization grants.
pub trait HistoricalMessageReader: Send + Sync + 'static {
    /// At most 500 distinct IDs. Omit deleted messages, deleted roots, and invalid
    /// parent/channel relationships. Never create threads or update activity.
    fn lookup_historical_targets(
        &self,
        ids: &[Uuid],
    ) -> impl Future<Output = Result<Vec<super::historical::HistoricalMessageTarget>, MessageError>> + Send;
}

/// Silent historical persistence for trusted import compositions. Implementations
/// atomically persist only messages, thread structure, reactions and user mentions:
/// no activity, sharing, notifications, bots, contacts, broker or realtime effects.
/// The caller authorizes the channel and owns source deduplication. Importers that
/// also commit mappings/checkpoints must compose owning-crate transaction helpers
/// instead of calling this standalone transaction boundary.
pub trait HistoricalMessageRepository: Send + Sync + 'static {
    /// Insert a bounded batch. Existing message IDs reject the whole batch; source
    /// mappings must be resolved before calling. Roots may precede replies in an
    /// earlier batch or appear anywhere in this one.
    fn insert_historical(
        &self,
        batch: &super::historical::HistoricalBatch,
    ) -> impl Future<Output = Result<(), MessageError>> + Send;
}

/// Publish committed changes, deriving delivery policy from the persisted parent.
pub trait MessageEventPublisher: Send + Sync + 'static {
    /// Deliver a change through realtime and contextual notification adapters.
    fn publish(
        &self,
        event: MessageEvent,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;
}

/// Resolves access to referenced entities before a message transaction begins.
/// Implementations must never grant access as a side effect of this check.
pub trait MessageReferenceAccess: Send + Sync + 'static {
    /// Whether this principal can view the referenced entity now.
    fn can_view<'a>(
        &'a self,
        auth: &'a entity_access_core::models::EntityAccessAuth,
        entity_type: entity_access_core::models::EntityType,
        entity_id: &'a str,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<bool, MessageError>> + Send + 'a>>;
}

/// Safe default for compositions that do not provide an entity access adapter.
pub struct DenyMessageReferences;
impl MessageReferenceAccess for DenyMessageReferences {
    fn can_view<'a>(
        &'a self,
        _: &'a entity_access_core::models::EntityAccessAuth,
        _: entity_access_core::models::EntityType,
        _: &'a str,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<bool, MessageError>> + Send + 'a>> {
        Box::pin(async { Ok(false) })
    }
}

/// Parses the tracked references in raw bot-authored Markdown.
pub trait MessageMentionExtractor: Send + Sync + 'static {
    /// Extract canonical entity and user/bot mentions from a message body.
    fn extract<'a>(
        &'a self,
        content: &'a str,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<Vec<SimpleMention>, MessageError>> + Send + 'a>>;
}
/// Message compositions that do not create raw bot Markdown.
pub struct NoMessageMentionExtractor;
impl MessageMentionExtractor for NoMessageMentionExtractor {
    fn extract<'a>(
        &'a self,
        _: &'a str,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<Vec<SimpleMention>, MessageError>> + Send + 'a>>
    {
        Box::pin(async { Ok(vec![]) })
    }
}

/// Delivery disabled explicitly for tests and isolated callers.
#[derive(Clone, Copy)]
pub struct NoMessageEventPublisher;
impl MessageEventPublisher for NoMessageEventPublisher {
    async fn publish(&self, _event: MessageEvent) -> Result<(), rootcause::Report> {
        Ok(())
    }
}

/// Uploaded media whose displayed size the server can read from the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticMediaKind {
    /// A `static/image` attachment.
    Image,
    /// A `static/video` attachment.
    Video,
}

/// The size an uploaded file is shown at, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticMediaSize {
    /// Displayed width.
    pub width: u32,
    /// Displayed height.
    pub height: u32,
}

/// Reads the displayed size of uploaded images and videos, for attachments
/// whose sender didn't say. Object-safe (the service holds it as `Arc<dyn>`),
/// hence `async_trait`.
#[async_trait::async_trait]
pub trait StaticMediaSizes: Send + Sync + 'static {
    /// The file's displayed size, or `None` when its headers don't say (a
    /// format the reader doesn't know). An error means it couldn't be read.
    async fn size(
        &self,
        kind: StaticMediaKind,
        file_id: Uuid,
    ) -> Result<Option<StaticMediaSize>, rootcause::Report>;
}

/// Compositions that never receive uploaded media, such as readers. A
/// composition that posts or edits messages wires a real reader; one that
/// doesn't logs every unsized upload as unreadable, naming this cause.
pub struct NoStaticMediaSizes;
#[async_trait::async_trait]
impl StaticMediaSizes for NoStaticMediaSizes {
    async fn size(
        &self,
        _: StaticMediaKind,
        _: Uuid,
    ) -> Result<Option<StaticMediaSize>, rootcause::Report> {
        Err(rootcause::report!(
            "this message service has no media size reader (with_media_sizes)"
        ))
    }
}

/// Current human membership used to resolve authored channel group mentions.
#[async_trait::async_trait]
pub trait MessageGroupRecipients: Send + Sync + 'static {
    /// Read active human members; callers have already verified the posting capability.
    async fn channel_members(
        &self,
        channel: Uuid,
    ) -> Result<Vec<macro_user_id::user_id::MacroUserIdStr<'static>>, MessageError>;
}
/// Reject group mentions in contexts that do not supply channel membership.
pub struct NoMessageGroups;
#[async_trait::async_trait]
impl MessageGroupRecipients for NoMessageGroups {
    async fn channel_members(
        &self,
        _: Uuid,
    ) -> Result<Vec<macro_user_id::user_id::MacroUserIdStr<'static>>, MessageError> {
        Err(MessageError::Invalid(
            "channel group mentions are unavailable",
        ))
    }
}

/// Channel facts displayed inline; message/view actions would duplicate content.
pub const CHANNEL_TIMELINE: TimelineSelection = TimelineSelection::new(
    &[
        ActionTag::Renamed,
        ActionTag::PictureChanged,
        ActionTag::ParticipantAdded,
        ActionTag::ParticipantRemoved,
        ActionTag::CallEnded,
        ActionTag::AccessRequested,
        ActionTag::AgentRequested,
    ],
    &[],
);

/// The activity a parent's timeline shows next to its messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimelineActivitySource {
    /// Activity entity type that records facts about the parent.
    pub entity_type: activity_core::EntityType,
    /// What is shown inline; anything else stays in the activity feed.
    pub selection: TimelineSelection,
}

/// Which activity, if any, belongs in a parent's timeline. Parents without a
/// source read message-only timelines; adding one is a deliberate choice here.
pub fn timeline_activity(parent: &MessageParent) -> Option<TimelineActivitySource> {
    match parent {
        MessageParent::Channel(_) => Some(TimelineActivitySource {
            entity_type: activity_core::EntityType::Channel,
            selection: CHANNEL_TIMELINE,
        }),
        MessageParent::Document(_)
        | MessageParent::Initiative(_)
        | MessageParent::CrmCompany(_)
        | MessageParent::CrmContact(_)
        | MessageParent::Call(_) => None,
    }
}

/// The timeline, if any, that shows this activity: the same declaration as
/// [`timeline_activity`], so live delivery and reads never disagree.
pub fn timeline_parent(activity: &activity_core::Activity) -> Option<MessageParent> {
    let parent = match activity.entity_type {
        activity_core::EntityType::Channel => {
            MessageParent::Channel(activity.entity_id.parse().ok()?)
        }
        _ => return None,
    };
    let source = timeline_activity(&parent)?;
    (source.entity_type == activity.entity_type && source.selection.includes(&activity.action))
        .then_some(parent)
}

/// Identity of an initiative (a project in the app) that hosts a discussion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitiativeParentFacts {
    /// Display name.
    pub name: String,
    /// The initiative's owner.
    pub owner_id: String,
}

/// Read-only initiative identity, implemented by the initiative domain.
/// Returned facts grant nothing: callers verify capabilities before exposing them.
pub trait InitiativeParentReader: Send + Sync + 'static {
    /// The facts for a live initiative, or `None` once it has been deleted.
    fn read_initiative_parent(
        &self,
        id: Uuid,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<Option<InitiativeParentFacts>, rootcause::Report>,
                > + Send
                + '_,
        >,
    >;
}

/// Identity of a CRM company or contact that hosts a discussion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrmParentFacts {
    /// The team that owns the record.
    pub team_id: Uuid,
    /// The company itself, or the contact's company (`None` for a
    /// contact without one).
    pub company_id: Option<Uuid>,
    /// Display name: a company's custom or directory name (else its primary
    /// domain), a contact's name (else its email).
    pub name: String,
}

/// Read-only CRM parent identity, implemented by the CRM domain. Returned facts
/// grant nothing: callers verify capabilities before exposing them.
pub trait CrmParentReader: Send + Sync + 'static {
    /// The facts for a live CRM company or contact parent, or `None` once it has
    /// been deleted or when the parent is not a CRM record.
    fn read_crm_parent(
        &self,
        parent: &MessageParent,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<Option<CrmParentFacts>, rootcause::Report>>
                + Send
                + '_,
        >,
    >;

    /// The users in the Owner field of the company's entries in its team's
    /// live company pipelines: the people who own its deals.
    fn company_deal_owners(
        &self,
        company_id: Uuid,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<Vec<String>, rootcause::Report>> + Send + '_>,
    >;
}
