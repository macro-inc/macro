#[cfg(test)]
mod test;

use super::LexicalClient;
use crate::types::{CognitionResponseData, CognitionV2ResponseData};
use message_parent::MessageParent;
use trigger_context::TriggerContext;

use crate::types::MarkdownParseResult;
use agent_fold_core::model::MessageId;
use anyhow::{Context, Result};
use serde::de::DeserializeOwned;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct LexicalResponseItem {
    node_id: String,
    content: String,
    raw_content: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct LexicalResponse {
    data: Vec<LexicalResponseItem>,
}

/// Options for creating a Lexical markdown snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarkdownSnapshotOptions {
    /// Property definition IDs to pin; `None` preserves implicit editor defaults.
    pub initial_pins: Option<Vec<String>>,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct MarkdownSnapshotRequest<'a> {
    markdown: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    initial_pins: Option<&'a [String]>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct MarkdownResponse {
    data: String,
}

#[derive(Debug, serde::Serialize)]
struct MentionsRequest<'a> {
    markdown: &'a str,
}

#[derive(Debug, serde::Serialize)]
struct HtmlRequest<'a> {
    markdown: &'a str,
}

#[derive(serde::Serialize)]
struct EmailTranslationRegionsRequest<'a> {
    html: &'a str,
}

/// An email body whose signature, quoted history and hidden content are
/// replaced by `<x p="N"></x>`, with each original in `regions[N]`.
#[derive(Debug, serde::Deserialize)]
pub struct EmailTranslationRegions {
    /// The body with placeholders.
    pub html: String,
    /// Original markup per placeholder, in document order.
    pub regions: Vec<String>,
}

/// An email body rendered from markdown: the two parts a MIME message carries.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RenderedBody {
    /// The HTML body, exported the way the draft composer exports it.
    pub html: String,
    /// The plain-text alternative.
    pub text: String,
}

#[derive(Debug, serde::Serialize)]
struct ExtractReplyRequest<'a> {
    markdown: &'a str,
}

/// The leading `ReplyTargetNode` extracted from markdown by the lexical
/// service `/extract-reply` endpoint, when the markdown is an explicit reply.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedExplicitReply {
    /// Entity containing the targeted message.
    pub parent: MessageParent,
    /// Targeted message.
    pub target_message_id: String,
    /// Thread containing the targeted message.
    pub target_thread_id: String,
    /// Static one-line preview rendered by the reply target.
    pub display_text: String,
    /// Sender of the targeted message — who the author replied to.
    pub sender_id: String,
}

/// Wire shape of an extracted reply target. Reply targets serialized before
/// message parents existed name only a `channelId`; both shapes decode.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExtractedExplicitReplyWire {
    #[serde(default)]
    parent: Option<MessageParent>,
    #[serde(default)]
    channel_id: Option<String>,
    target_message_id: String,
    target_thread_id: String,
    display_text: String,
    sender_id: String,
}

impl<'de> serde::Deserialize<'de> for ExtractedExplicitReply {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = ExtractedExplicitReplyWire::deserialize(deserializer)?;
        let parent = match (wire.parent, wire.channel_id) {
            (Some(parent), _) => parent,
            (None, Some(channel_id)) => MessageParent::parse("channel", &channel_id)
                .map_err(|_| serde::de::Error::custom("reply target channelId is not a uuid"))?,
            (None, None) => return Err(serde::de::Error::missing_field("parent")),
        };
        Ok(Self {
            parent,
            target_message_id: wire.target_message_id,
            target_thread_id: wire.target_thread_id,
            display_text: wire.display_text,
            sender_id: wire.sender_id,
        })
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExtractReplyResponse {
    reply: Option<ExtractedExplicitReply>,
}

/// An entity mention extracted from markdown by the lexical service
/// `/mentions` endpoint, in the shape channel messages track them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedMention {
    /// Mentioned entity type (e.g. `document`, `channel`, `user`).
    pub entity_type: String,
    /// Mentioned entity id.
    pub entity_id: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct MentionsResponse {
    mentions: Vec<ExtractedMention>,
}

/// A static image to serialize through Lexical's image node and markdown transformer.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageMarkdownRequest<'a> {
    /// Static file capability identifier.
    pub static_file_id: &'a str,
    /// Permanent image URL.
    pub url: &'a str,
    /// Intrinsic pixel width.
    pub width: u32,
    /// Intrinsic pixel height.
    pub height: u32,
}

/// The Magic Chip embedded in an agent-session announcement, in the shape the
/// lexical service `/agent-announcement` endpoint validates.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentAnnouncementChip {
    /// Agent session the chip anchors.
    pub agent_session_id: String,
    /// Dedicated channel of the agent session, for chips old enough to
    /// predate sessions standing alone. New chips carry only the session.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<String>,
    /// Folded user message that prompts the anchored agent response.
    pub prompted_message: MessageId,
    /// Persisted chip status (e.g. `booting`).
    pub status: String,
}

/// The message targeted by an agent-session announcement, in the shape the
/// lexical service's `ReplyTargetNode` validates.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentAnnouncementReplyTarget {
    /// Entity containing the targeted message.
    pub parent: MessageParent,
    /// Channel containing the targeted message, for channel parents. Sent
    /// beside `parent` for the reply-target shape that predates parents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<String>,
    /// Targeted message.
    pub target_message_id: String,
    /// Thread containing the targeted message.
    pub target_thread_id: String,
    /// Static one-line preview rendered by the reply target.
    pub display_text: String,
    /// Sender of the targeted message.
    pub sender_id: String,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentAnnouncementRequest<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    reply_target: Option<&'a AgentAnnouncementReplyTarget>,
    chip: &'a AgentAnnouncementChip,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct AgentAnnouncementResponse {
    markdown: String,
}

/// Connection chip metadata interpreted by the editor and lexical service.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentConnectionChip {
    /// Integration or harness slug.
    pub app_slug: String,
    /// Display name on the connection chip.
    pub name: String,
    /// Settings surface: `connections` or `harness`.
    pub target: String,
}

/// Structured explanation and action for a mention that requires account setup.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentConnectionPrompt {
    /// Bot handle rendered as inline code, such as `@cursor`.
    pub agent_tag: String,
    /// Plain text explaining the required setup.
    pub message: String,
    /// Connection action rendered by Lexical.
    pub chip: AgentConnectionChip,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentConnectionPromptRequest<'a> {
    connection_prompt: &'a AgentConnectionPrompt,
}

/// What a chat agent's thread message says below its session link, in the
/// shape the lexical service `/agent-announcement` endpoint validates.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AgentChatReplyBody {
    /// The spinner while the turn runs.
    Pending,
    /// Prose, posted as written: the answer, or what the harness says for a
    /// turn that answered with nothing or stopped to ask.
    Markdown {
        /// The prose, as channel markdown.
        markdown: String,
    },
    /// The reply's segments in order: passages as written, and the steps
    /// between them as a node viewers of the session see live.
    Segments {
        /// Passages and steps, in the order the agent produced them.
        segments: Vec<AgentReplySegment>,
        /// Show the spinner after the segments: the turn is still running.
        pending: bool,
        /// A closing line the harness wrote: stopped, failed, said nothing.
        #[serde(skip_serializing_if = "Option::is_none")]
        footer: Option<String>,
    },
}

/// One segment of an agent's reply, as a channel message shows it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AgentReplySegment {
    /// A passage, posted as written.
    Prose {
        /// The passage, as channel markdown.
        markdown: String,
    },
    /// The steps between two passages.
    Activity {
        /// The turn whose reply this is.
        turn: u32,
        /// The segment's index within the reply.
        segment: u32,
        /// The steps as the session's fold worded them.
        rows: Vec<AgentActivityRow>,
        /// Whether the segment can still gain steps.
        sealed: bool,
    },
}

/// One step of an agent's work, for the activity node's snapshot.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AgentActivityRow {
    /// The tool call's id.
    pub id: String,
    /// What happened, as a verb phrase.
    pub label: String,
    /// What it happened to, when safe to show.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Where it got to.
    pub status: AgentActivityStatus,
    /// What the step put in front of the person, in the session fold's card
    /// shape: a view the agent presented.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<agent_fold_core::model::ActivityCard>,
}

/// Where one step of an agent's work got to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentActivityStatus {
    /// Started and not finished.
    Running,
    /// Finished successfully.
    Completed,
    /// Finished unsuccessfully.
    Failed,
    /// Still running when its turn ended.
    Interrupted,
}

/// A chat agent's thread message in one of its states.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentChatReply {
    /// Session the message speaks for; linked ahead of the body.
    pub session_id: String,
    pub body: AgentChatReplyBody,
    /// Whether to lead with the session link. Absent means yes; a private
    /// conversation's messages are the session and repeat no link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<bool>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentChatReplyRequest<'a> {
    chat_reply: &'a AgentChatReply,
}

/// A person an agent session acts for or hears from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct AgentContextPerson<'a> {
    /// Their Macro user id.
    pub id: &'a str,
    /// How a reader names them.
    pub name: &'a str,
}

/// The agent a prompt is for, so it knows the name people call it by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct AgentContextAgent<'a> {
    /// Its sender id, `bot|{id}`.
    pub id: &'a str,
    /// Its display name.
    pub name: &'a str,
    /// Its `@` handle, without the `@`.
    pub handle: &'a str,
}

/// Whose access an agent session runs with, and who sent the prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct AgentContextPeople<'a> {
    /// The session's owner.
    pub owner: AgentContextPerson<'a>,
    /// The prompt's sender; absent when a bot sent it on nobody's behalf.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sender: Option<AgentContextPerson<'a>>,
}

/// When a prompt was sent, as the person reading the reply keeps time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentContextCurrentTime<'a> {
    /// ISO 8601 timestamp carrying the time zone's UTC offset.
    pub iso: &'a str,
    /// The same instant written out for a reader.
    pub local: &'a str,
    /// IANA zone `iso` is in; absent when unknown and `iso` is UTC.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<&'a str>,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentContextRequest<'a> {
    prompt_markdown: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    instructions: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent: Option<&'a AgentContextAgent<'a>>,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    people: Option<&'a AgentContextPeople<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    current_time: Option<&'a AgentContextCurrentTime<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    trigger: Option<&'a TriggerContext>,
}

#[derive(Debug, Clone, serde::Deserialize)]
struct AgentContextResponse {
    markdown: String,
}

/// The live text of a comment mark, resolved from the current document by the
/// lexical service `/comment-mark` endpoint. Both fields are bounded there.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentMarkContext {
    /// The text the mark covers now.
    pub marked_text: String,
    /// The block or blocks containing the mark, windowed around it.
    pub surrounding_text: String,
}

#[derive(Debug, Clone, serde::Deserialize)]
struct CommentMarkResponse {
    data: Option<CommentMarkContext>,
}

/// Rendering target supported by the lexical service `/markdown` endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkdownTarget {
    /// Internal XML-tagged markdown (lossless round-trip format).
    Internal,
    /// GitHub-flavored markdown for external consumption.
    External,
    /// Compact embedding-friendly text: internal markdown with mentions
    /// reduced to display names plus the ids they reference. Used for task
    /// duplicate detection.
    Embedding,
}

impl MarkdownTarget {
    fn as_str(self) -> &'static str {
        match self {
            MarkdownTarget::Internal => "internal",
            MarkdownTarget::External => "external",
            MarkdownTarget::Embedding => "embedding",
        }
    }
}

/// Markdown rendered in the compact embedding format ([`MarkdownTarget::Embedding`]):
/// internal markdown with mentions reduced to display names plus their ids. This
/// is the only format the task-dedup embedder should ever see, so it is a newtype
/// rather than a bare `String` — the type is the guarantee.
///
/// There is deliberately no `From<String>`. Obtain one only from
/// [`LexicalClient::get_embedding_markdown`] (the authoritative backend render)
/// or [`EmbeddingMarkdown::from_client_trusted`] (when the frontend already
/// rendered it with lexical-core's `markdownToEmbeddingText`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbeddingMarkdown(String);

impl EmbeddingMarkdown {
    /// Wraps markdown the client rendered in embedding format itself (lexical-core
    /// `markdownToEmbeddingText`, the same output as the service's
    /// `target=embedding`). Named to make the trust boundary explicit wherever a
    /// caller vouches for client-supplied text instead of rendering it here.
    pub fn from_client_trusted(markdown: String) -> Self {
        Self(markdown)
    }

    /// An empty body, for tasks embedded by title alone (e.g. when the embedding
    /// render is unavailable and we degrade to title-only rather than embed
    /// wrong-format text).
    pub fn empty() -> Self {
        Self(String::new())
    }

    /// The underlying embedding-format text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Consumes the wrapper, returning the owned text.
    pub fn into_string(self) -> String {
        self.0
    }
}

impl AsRef<str> for EmbeddingMarkdown {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<LexicalResponseItem> for MarkdownParseResult {
    fn from(result: LexicalResponseItem) -> MarkdownParseResult {
        MarkdownParseResult {
            node_id: result.node_id,
            content: result.content,
            raw_content: result.raw_content,
        }
    }
}

/// An answer from the lexical service other than `200 OK`. It keeps the
/// status, what the body said about the document and the class of error the
/// service failed with, never the body itself, which can quote document
/// content.
#[derive(Debug)]
pub struct UnexpectedResponse {
    status: reqwest::StatusCode,
    document_not_found: bool,
    kind: Option<String>,
}

/// The message the lexical service answers with when the sync service holds
/// no copy of a document.
const DOCUMENT_NOT_FOUND: &str = "Document not found";

impl UnexpectedResponse {
    /// Whether the lexical service answered that the sync service holds no
    /// copy of the document, as opposed to a 404 from a route or gateway.
    pub fn is_document_not_found(&self) -> bool {
        self.document_not_found
    }

    fn new(status: reqwest::StatusCode, body: &str) -> Self {
        let body = serde_json::from_str::<serde_json::Value>(body).unwrap_or_default();
        Self {
            status,
            document_not_found: status == reqwest::StatusCode::NOT_FOUND
                && body["message"] == DOCUMENT_NOT_FOUND,
            kind: body["kind"].as_str().map(str::to_owned),
        }
    }
}

impl std::fmt::Display for UnexpectedResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the lexical service answered {}", self.status)?;
        if let Some(kind) = &self.kind {
            write!(f, " ({kind})")?;
        }
        Ok(())
    }
}

impl std::error::Error for UnexpectedResponse {}

pub(crate) async fn check_response(response: reqwest::Response) -> Result<reqwest::Response> {
    if response.status() == reqwest::StatusCode::OK {
        return Ok(response);
    }
    let status = response.status();
    let body = response.text().await?;
    let unexpected = UnexpectedResponse::new(status, &body);
    // The body is never logged: it can quote document content.
    tracing::error!(
        status = %status,
        body_bytes = body.len(),
        kind = unexpected.kind.as_deref(),
        "unexpected response from lexical service"
    );
    Err(unexpected.into())
}

impl LexicalClient {
    #[tracing::instrument(skip(self), err)]
    pub async fn parse_markdown(&self, document_id: &str) -> Result<Vec<MarkdownParseResult>> {
        let url = format!("{}/search/{}", self.url, document_id);
        let response = check_response(self.client.get(&url).send().await?).await?;
        let data: LexicalResponse = response.json().await?;
        Ok(data.data.into_iter().map(Into::into).collect())
    }

    /// Fetches the full document rendered as a single markdown string in the
    /// requested target format.
    #[tracing::instrument(skip(self), err)]
    pub async fn get_markdown(&self, document_id: &str, target: MarkdownTarget) -> Result<String> {
        let url = format!(
            "{}/markdown/{}?target={}",
            self.url,
            document_id,
            target.as_str()
        );
        let response: MarkdownResponse = self.get_json(&url).await?;
        Ok(response.data)
    }

    /// Fetches a document as agents read it: lossless internal markdown, with
    /// mentions, tables and other rich nodes as `<m-*>` tags, so the text can be
    /// written back (SDK `setContent`) without losing them. Use this for every
    /// read that reaches an agent; external markdown is for email and GitHub.
    pub async fn get_agent_markdown(&self, document_id: &str) -> Result<String> {
        self.get_markdown(document_id, MarkdownTarget::Internal)
            .await
    }

    /// Fetches the document body rendered as [embedding-format markdown](EmbeddingMarkdown),
    /// typed so callers can only consume it as an [`EmbeddingMarkdown`]. Prefer
    /// this over [`get_markdown`](Self::get_markdown) with
    /// [`MarkdownTarget::Embedding`] anywhere the result feeds task-dedup.
    #[tracing::instrument(skip(self), err)]
    pub async fn get_embedding_markdown(&self, document_id: &str) -> Result<EmbeddingMarkdown> {
        let markdown = self
            .get_markdown(document_id, MarkdownTarget::Embedding)
            .await?;
        Ok(EmbeddingMarkdown(markdown))
    }

    /// Resolve a comment mark against the live document: `None` when the
    /// document no longer carries it. Performs no access check of its own, so
    /// callers must already hold access to the document.
    #[tracing::instrument(skip(self), err)]
    pub async fn resolve_comment_mark(
        &self,
        document_id: &str,
        mark_id: &str,
    ) -> Result<Option<CommentMarkContext>> {
        let url = format!("{}/comment-mark/{}/{}", self.url, document_id, mark_id);
        let response: CommentMarkResponse = self.get_json(&url).await?;
        Ok(response.data)
    }

    #[tracing::instrument(skip(self), err)]
    pub async fn parse_markdown_for_ai(&self, document_id: &str) -> Result<CognitionResponseData> {
        let url = format!("{}/cognition/{}", self.url, document_id);
        self.get_json(&url).await
    }

    #[tracing::instrument(skip(self), err)]
    pub async fn parse_markdown_for_ai_from_url(
        &self,
        presigned_url: &str,
    ) -> Result<CognitionResponseData> {
        let url = format!("{}/cognition/presigned", self.url);
        let response = check_response(
            self.client
                .get(&url)
                .query(&[("url", presigned_url)])
                .send()
                .await?,
        )
        .await?;
        response.json().await.context("unexpected response")
    }

    #[tracing::instrument(skip(self), err)]
    pub async fn parse_cognition_v2(&self, document_id: &str) -> Result<CognitionV2ResponseData> {
        let url = format!("{}/cognitionv2/{}", self.url, document_id);
        self.get_json(&url).await
    }

    #[tracing::instrument(skip(self, markdown), err)]
    pub async fn markdown_to_loro_snapshot(
        &self,
        markdown: &str,
        options: MarkdownSnapshotOptions,
    ) -> Result<Vec<u8>> {
        let url = format!("{}/snapshot/markdown", self.url);
        let response = check_response(
            self.client
                .post(&url)
                .json(&MarkdownSnapshotRequest {
                    markdown,
                    initial_pins: options.initial_pins.as_deref(),
                })
                .send()
                .await?,
        )
        .await?;

        let bytes = response.bytes().await?;
        Ok(bytes.to_vec())
    }

    /// Renders `markdown` to an email-ready HTML body via the lexical
    /// service, so a caller with no browser composer — the `SendEmail` tool,
    /// whose body the model writes as markdown — produces the same HTML the
    /// composer would have exported.
    #[tracing::instrument(skip(self, markdown), err)]
    pub async fn markdown_to_html(&self, markdown: &str) -> Result<RenderedBody> {
        let url = format!("{}/html", self.url);
        let response = check_response(
            self.client
                .post(&url)
                .json(&HtmlRequest { markdown })
                .send()
                .await?,
        )
        .await?;
        response.json().await.context("unexpected response")
    }

    /// Replaces the regions of an email body that message translation never
    /// translates (signature, quoted history, hidden content) with placeholders.
    #[tracing::instrument(skip_all, err)]
    pub async fn email_translation_regions(&self, html: &str) -> Result<EmailTranslationRegions> {
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = check_response(
            self.client
                .post(format!("{}/email/translation-regions", self.url))
                .headers(headers)
                .json(&EmailTranslationRegionsRequest { html })
                .send()
                .await?,
        )
        .await?;
        response.json().await.context("unexpected response")
    }

    /// Parses `markdown` via the lexical service and returns the entity
    /// mentions it contains.
    #[tracing::instrument(skip(self, markdown), err)]
    pub async fn extract_mentions(&self, markdown: &str) -> Result<Vec<ExtractedMention>> {
        let url = format!("{}/mentions", self.url);
        let response = check_response(
            self.client
                .post(&url)
                .json(&MentionsRequest { markdown })
                .send()
                .await?,
        )
        .await?;
        let data: MentionsResponse = response.json().await.context("unexpected response")?;
        Ok(data.mentions)
    }

    /// Compose dimension-preserving channel markup from a real Lexical image node.
    #[tracing::instrument(skip_all, err)]
    pub async fn compose_image_markdown(&self, image: &ImageMarkdownRequest<'_>) -> Result<String> {
        let response = check_response(
            self.client
                .post(format!("{}/image-markdown", self.url))
                .json(image)
                .send()
                .await?,
        )
        .await?;
        let data: AgentAnnouncementResponse =
            response.json().await.context("unexpected response")?;
        Ok(data.markdown)
    }

    /// Composes the channel message announcing an agent session — a structured
    /// reply target above the session's Magic Chip — via the lexical service,
    /// so the markdown is built from real Lexical nodes.
    #[tracing::instrument(skip(self, reply_target, chip), err)]
    pub async fn compose_agent_announcement(
        &self,
        reply_target: Option<&AgentAnnouncementReplyTarget>,
        chip: &AgentAnnouncementChip,
    ) -> Result<String> {
        let url = format!("{}/agent-announcement", self.url);
        let response = check_response(
            self.client
                .post(&url)
                .json(&AgentAnnouncementRequest { reply_target, chip })
                .send()
                .await?,
        )
        .await?;
        let data: AgentAnnouncementResponse =
            response.json().await.context("unexpected response")?;
        Ok(data.markdown)
    }

    /// Compose an account setup reply through the lexical service's real nodes.
    #[tracing::instrument(skip(self, prompt), err)]
    pub async fn compose_agent_connection_prompt(
        &self,
        prompt: &AgentConnectionPrompt,
    ) -> Result<String> {
        let url = format!("{}/agent-announcement", self.url);
        let response = check_response(
            self.client
                .post(&url)
                .json(&AgentConnectionPromptRequest {
                    connection_prompt: prompt,
                })
                .send()
                .await?,
        )
        .await?;
        let data: AgentAnnouncementResponse =
            response.json().await.context("unexpected response")?;
        Ok(data.markdown)
    }

    /// Compose a chat agent's thread message - its session link over the
    /// spinner or its prose - through the lexical service's real nodes.
    #[tracing::instrument(skip(self, reply), err)]
    pub async fn compose_agent_chat_reply(&self, reply: &AgentChatReply) -> Result<String> {
        let url = format!("{}/agent-announcement", self.url);
        let response = check_response(
            self.client
                .post(&url)
                .json(&AgentChatReplyRequest { chat_reply: reply })
                .send()
                .await?,
        )
        .await?;
        let data: AgentAnnouncementResponse =
            response.json().await.context("unexpected response")?;
        Ok(data.markdown)
    }

    /// Sanitizes an agent prompt and optionally composes it with why the
    /// agent was called via the lexical service, so internal nodes and
    /// escaping are handled by Lexical rather than by the caller.
    // Records nothing it is given: the people are addresses, and the prompt
    // and instructions may carry what must stay off traces.
    #[tracing::instrument(skip_all, err)]
    pub async fn compose_agent_context(
        &self,
        prompt_markdown: &str,
        instructions: Option<&str>,
        agent: Option<&AgentContextAgent<'_>>,
        people: Option<&AgentContextPeople<'_>>,
        current_time: Option<&AgentContextCurrentTime<'_>>,
        trigger: Option<&TriggerContext>,
    ) -> Result<String> {
        let url = format!("{}/agent-context", self.url);
        let response = check_response(
            self.client
                .post(&url)
                .json(&AgentContextRequest {
                    prompt_markdown,
                    instructions,
                    agent,
                    people,
                    current_time,
                    trigger,
                })
                .send()
                .await?,
        )
        .await?;
        let data: AgentContextResponse = response.json().await.context("unexpected response")?;
        Ok(data.markdown)
    }

    /// Parses `markdown` via the lexical service and returns the leading
    /// `ReplyTargetNode` when it is followed by the author's non-empty reply.
    /// Standard Markdown blockquotes carry no reply semantics.
    #[tracing::instrument(skip(self, markdown), err)]
    pub async fn extract_explicit_reply(
        &self,
        markdown: &str,
    ) -> Result<Option<ExtractedExplicitReply>> {
        let url = format!("{}/extract-reply", self.url);
        let response = check_response(
            self.client
                .post(&url)
                .json(&ExtractReplyRequest { markdown })
                .send()
                .await?,
        )
        .await?;
        let data: ExtractReplyResponse = response.json().await.context("unexpected response")?;
        Ok(data.reply)
    }

    async fn get_json<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = check_response(self.client.get(url).headers(headers).send().await?).await?;
        response.json().await.context("unexpected response")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lexical_response_to_markdown_results() {
        let json_data = r#"
        {
            "data": [
                {
                    "nodeId": "test-node-1",
                    "content": "Hello world",
                    "rawContent": "{\"type\":\"paragraph\",\"children\":[{\"text\":\"Hello world\"}]}"
                },
                {
                    "nodeId": "test-node-2",
                    "content": "Test content",
                    "rawContent": "{\"type\":\"paragraph\",\"children\":[{\"text\":\"Test content\"}]}"
                }
            ]
        }
        "#;

        let lexical_response: LexicalResponse = serde_json::from_str(json_data).unwrap();
        let results: Vec<MarkdownParseResult> = lexical_response
            .data
            .into_iter()
            .map(|item| item.into())
            .collect();

        assert_eq!(results.len(), 2);
        assert_eq!(results[0].node_id, "test-node-1");
        assert_eq!(results[0].content, "Hello world");
        assert_eq!(
            results[0].raw_content,
            "{\"type\":\"paragraph\",\"children\":[{\"text\":\"Hello world\"}]}"
        );
        assert_eq!(results[1].node_id, "test-node-2");
        assert_eq!(results[1].content, "Test content");
    }

    #[test]
    fn test_cognition_v2_deserialization() {
        use crate::types::{CognitionV2ResponseData, NewMdNode};

        let json_data = r##"
        {
            "data": [
                {
                    "type": "generic",
                    "nodeId": "abc123",
                    "content": "# Hello",
                    "tag": "heading"
                },
                {
                    "type": "staticImage",
                    "url": "https://example.com/image.png"
                },
                {
                    "type": "dssImage",
                    "id": "dss-image-456"
                },
                {
                    "type": "generic",
                    "nodeId": "def789",
                    "content": "Some paragraph text",
                    "tag": "paragraph"
                }
            ]
        }
        "##;

        let response: CognitionV2ResponseData = serde_json::from_str(json_data).unwrap();
        assert_eq!(response.data.len(), 4);

        match &response.data[0] {
            NewMdNode::Generic(node) => {
                assert_eq!(node.node_id, "abc123");
                assert_eq!(node.content, "# Hello");
                assert_eq!(node.tag, "heading");
            }
            _ => panic!("expected Generic node"),
        }

        match &response.data[1] {
            NewMdNode::StaticImage { url } => {
                assert_eq!(url, "https://example.com/image.png");
            }
            _ => panic!("expected StaticImage node"),
        }

        match &response.data[2] {
            NewMdNode::DssImage { id } => {
                assert_eq!(id, "dss-image-456");
            }
            _ => panic!("expected dssImage node"),
        }
    }

    #[test]
    fn extract_reply_response_deserializes_a_target() {
        let json = r#"{
            "reply": {
                "parent": {"type": "document", "id": "doc-1"},
                "targetMessageId": "message-1",
                "targetThreadId": "thread-1",
                "displayText": "please fix this",
                "senderId": "bot|00000000-0000-0000-0000-00000000b07a"
            }
        }"#;

        let response: ExtractReplyResponse = serde_json::from_str(json).unwrap();
        let reply = response.reply.expect("reply");
        assert_eq!(
            reply.parent,
            MessageParent::parse("document", "doc-1").unwrap()
        );
        assert_eq!(reply.target_message_id, "message-1");
        assert_eq!(reply.sender_id, "bot|00000000-0000-0000-0000-00000000b07a");
    }

    #[test]
    fn extract_reply_response_reads_a_channel_only_target_as_a_channel_parent() {
        let json = r#"{
            "reply": {
                "channelId": "00000000-0000-0000-0000-000000000001",
                "targetMessageId": "message-1",
                "targetThreadId": "thread-1",
                "displayText": "please fix this",
                "senderId": "macro|user@example.com"
            }
        }"#;

        let response: ExtractReplyResponse = serde_json::from_str(json).unwrap();
        let reply = response.reply.expect("reply");
        assert_eq!(
            reply.parent,
            MessageParent::parse("channel", "00000000-0000-0000-0000-000000000001").unwrap()
        );
    }

    #[test]
    fn announcement_reply_target_names_the_channel_beside_its_parent() {
        let target = AgentAnnouncementReplyTarget {
            parent: MessageParent::parse("channel", "00000000-0000-0000-0000-000000000001")
                .unwrap(),
            channel_id: Some("00000000-0000-0000-0000-000000000001".to_owned()),
            target_message_id: "message-1".to_owned(),
            target_thread_id: "thread-1".to_owned(),
            display_text: "please fix this".to_owned(),
            sender_id: "macro|user@example.com".to_owned(),
        };
        let value = serde_json::to_value(&target).unwrap();
        assert_eq!(value["parent"]["type"], "channel");
        assert_eq!(value["channelId"], "00000000-0000-0000-0000-000000000001");

        let document = AgentAnnouncementReplyTarget {
            parent: MessageParent::parse("document", "doc-1").unwrap(),
            channel_id: None,
            ..target
        };
        let value = serde_json::to_value(&document).unwrap();
        assert!(value.get("channelId").is_none());
        assert_eq!(value["parent"]["id"], "doc-1");
    }

    #[test]
    fn comment_mark_response_reads_a_resolved_or_missing_mark() {
        let found: CommentMarkResponse = serde_json::from_str(
            r#"{"data":{"markedText":"the phrase","surroundingText":"all of the phrase here"}}"#,
        )
        .unwrap();
        assert_eq!(
            found.data,
            Some(CommentMarkContext {
                marked_text: "the phrase".to_owned(),
                surrounding_text: "all of the phrase here".to_owned(),
            })
        );
        let missing: CommentMarkResponse = serde_json::from_str(r#"{"data":null}"#).unwrap();
        assert_eq!(missing.data, None);
    }

    #[test]
    fn extract_reply_response_deserializes_null() {
        let response: ExtractReplyResponse = serde_json::from_str(r#"{ "reply": null }"#).unwrap();
        assert!(response.reply.is_none());
    }
}
