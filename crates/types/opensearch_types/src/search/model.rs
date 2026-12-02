//! The hit a search returns, independent of the index it came from.

use chrono::{DateTime, Utc};

use crate::SearchEntityType;

/// Highlighted fragments of a hit, per matched field.
#[derive(Debug, serde::Serialize, serde::Deserialize, Default, Clone)]
pub struct Highlight {
    /// The highlight name match if present
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,

    /// The highlight content matches
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub content: Vec<String>,

    /// The highlight match on the user (owner) of the entity
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    /// The highlight match on the sender (email only)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sender: Option<String>,
    /// The highlight match on the recipients (email only)
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub recipients: Vec<String>,
    /// The highlight match on the cc (email only)
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cc: Vec<String>,
    /// The highlight match on the bcc (email only)
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bcc: Vec<String>,
}

/// Where a document hit points inside the document.
#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct SearchGotoDocument {
    /// The node id of the document.
    /// This is either a 0-indexed page number for pdfs (and docx since they are pdfs)
    /// or a uuid of a lexical node for md. This can be ignored for all other
    /// file types.
    pub node_id: String,
    /// The raw content of the document
    pub raw_content: Option<String>,
}

/// Where a chat hit points inside the chat.
#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct SearchGotoChat {
    /// The chat message id
    pub chat_message_id: uuid::Uuid,
    /// The role of the chat message
    pub role: String,
}

/// Where an email hit points inside the thread.
#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct SearchGotoEmail {
    /// The email message id
    pub email_message_id: uuid::Uuid,
    /// The bcc of the email
    pub bcc: Vec<String>,
    /// The cc of the email
    pub cc: Vec<String>,
    /// The inbox holding the email
    pub link_id: String,
    /// The labels of the email, when the caller may read its inbox's labels
    pub labels: Vec<String>,
    /// The sent_at timestamp of the email
    pub sent_at: Option<chrono::DateTime<chrono::Utc>>,
    /// The sender of the email
    pub sender: String,
    /// The recipients of the email
    pub recipients: Vec<String>,
}

/// Where a channel hit points inside the channel.
#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct SearchGotoChannel {
    /// The channel message id
    pub channel_message_id: uuid::Uuid,
    /// The thread the message is in, if it is a reply.
    pub thread_id: Option<uuid::Uuid>,
    /// The id of the message's sender.
    pub sender_id: String,
    /// When the message was created.
    pub created_at: chrono::DateTime<chrono::Utc>,
    /// When the message was last updated.
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

/// Where a call record hit points inside the transcript.
#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct SearchGotoCallRecord {
    /// The channel the call happened in, if any.
    pub channel_id: Option<uuid::Uuid>,
    /// The transcript the matched segment belongs to.
    pub transcript_id: uuid::Uuid,
    /// The id of the segment's speaker.
    pub speaker_id: String,
    /// Position of the segment in the transcript.
    pub sequence_num: i32,
    /// When the segment started.
    pub started_at: chrono::DateTime<chrono::Utc>,
    /// When the segment ended, if known.
    pub ended_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Everyone who took part in the call.
    pub participant_ids: Vec<String>,
}

/// Enum containing structs for all data needed to handle search "goto" in the frontend
#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
#[serde(untagged)]
pub enum SearchGotoContent {
    /// Goto data for an agent session hit.
    AgentSessions(SearchGotoAgentSession),
    /// Goto data for a document hit.
    Documents(SearchGotoDocument),
    /// Goto data for a chat hit.
    Chats(SearchGotoChat),
    /// Goto data for an email hit.
    Emails(SearchGotoEmail),
    /// Goto data for a channel hit.
    Channels(SearchGotoChannel),
    /// Goto data for a call record hit.
    CallRecords(SearchGotoCallRecord),
    // there is no goto needed for projects
}

/// Identity of a user-visible folded message within a session.
#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct SearchGotoAgentSession {
    /// Fold-assigned turn number.
    pub message_turn: u32,
    /// Side of the conversation within that turn.
    pub author: AgentSessionAuthor,
}

/// Author sides emitted by the ACP fold.
#[derive(Debug, serde::Serialize, serde::Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AgentSessionAuthor {
    /// User-authored prompt.
    User,
    /// Agent-authored response.
    Agent,
}

/// This struct represents a single search hit for a given entity
#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct SearchHit {
    /// The id of the entity
    pub entity_id: uuid::Uuid,
    /// The entity type
    pub entity_type: SearchEntityType,
    /// The score of the match
    pub score: Option<f64>,
    /// The highlight of the match
    pub highlight: Highlight,
    /// The goto content for the entity
    pub goto: Option<SearchGotoContent>,
    /// Timestamp for sorting across sources (None sorts to bottom)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<DateTime<Utc>>,
}

impl SearchHit {
    /// The message this hit is, where several hits share one entity (a
    /// channel's messages, an email thread's): the last key a page sorts and
    /// resumes by. `None` for a hit that is its entity.
    pub fn hit_id(&self) -> Option<uuid::Uuid> {
        match &self.goto {
            Some(SearchGotoContent::Channels(goto)) => Some(goto.channel_message_id),
            Some(SearchGotoContent::Emails(goto)) => Some(goto.email_message_id),
            _ => None,
        }
    }
}
