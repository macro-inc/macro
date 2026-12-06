//! Snapshots of an agent's mail, for the cards it posts into channels.
//!
//! Agent mail has no Macro email thread, so a card about one of the agent's
//! messages shows a snapshot Macro stores: the message's header fields and a
//! short plain-text excerpt, each capped. Code fills it from the agent's own
//! mailbox; nothing the caller passes but the message and channel ids goes
//! into it. Anyone in the channel can read it; nobody else learns it exists.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use crate::domain::models::{AgentMailboxError, MailMessage, ProviderMessageId};
use crate::domain::ports::{
    AgentDirectory, AgentMailboxRepository, ChannelParticipants, MailChanges, MailProvider,
    MailSnapshotRepository, OwnMail, TeammatesRollout,
};
use crate::domain::service::AgentMailboxService;

/// Longest excerpt, in characters.
pub const MAX_EXCERPT_CHARS: usize = 280;
/// Longest subject a snapshot keeps, in characters.
pub const MAX_SNAPSHOT_SUBJECT_CHARS: usize = 300;
/// Longest address a snapshot keeps, in characters.
pub const MAX_SNAPSHOT_ADDRESS_CHARS: usize = 320;
/// Most `to` addresses a snapshot keeps.
pub const MAX_SNAPSHOT_RECIPIENTS: usize = 20;

/// A snapshot's id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(transparent))]
pub struct MailSnapshotId(pub Uuid);

impl MailSnapshotId {
    /// A new id, ordered by creation time.
    #[must_use]
    pub fn generate() -> Self {
        Self(Uuid::now_v7())
    }
}

/// What Macro keeps of one message in an agent's mailbox, for a card in a
/// channel. Its fields are mail content: never log or trace them.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "camelCase"))]
pub struct MailSnapshot {
    /// Its id.
    pub snapshot_id: MailSnapshotId,
    /// The agent teammate whose mailbox holds the message.
    pub agent_user_id: MacroUserIdStr<'static>,
    /// The channel it was posted to.
    pub channel_id: Uuid,
    /// The provider's id for the message.
    pub message_id: ProviderMessageId,
    /// Subject line, at most 300 characters.
    pub subject: String,
    /// Sender address, at most 320 characters.
    pub from: String,
    /// Up to 20 recipient addresses, each at most 320 characters.
    pub to: Vec<String>,
    /// When the provider recorded the message.
    pub date: Option<DateTime<Utc>>,
    /// The start of its plain-text body, whitespace collapsed, at most 280
    /// characters.
    pub excerpt: String,
    /// How many files it offers as downloads.
    pub attachment_count: u16,
    /// When the snapshot was taken.
    pub created_at: DateTime<Utc>,
}

/// What storing a snapshot did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoredSnapshot {
    /// Stored now, under this id.
    Created(MailSnapshotId),
    /// One for the same agent, message and channel was stored before.
    Existing(MailSnapshotId),
}

impl StoredSnapshot {
    /// The id, whichever it is.
    #[must_use]
    pub fn id(self) -> MailSnapshotId {
        match self {
            Self::Created(id) | Self::Existing(id) => id,
        }
    }
}

/// The text cut to `max` characters, never inside one.
fn capped(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Runs of whitespace as one space, control characters dropped, trimmed.
fn one_line(text: &str) -> String {
    text.split_whitespace()
        .map(|word| {
            word.chars()
                .filter(|character| !character.is_control())
                .collect::<String>()
        })
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The excerpt a snapshot keeps of a plain-text body.
#[must_use]
pub fn excerpt(text_body: &str) -> String {
    capped(&one_line(text_body), MAX_EXCERPT_CHARS)
}

impl MailSnapshot {
    /// A snapshot of `message`, every field capped.
    #[must_use]
    pub fn of(
        message: &MailMessage,
        agent: MacroUserIdStr<'static>,
        channel_id: Uuid,
        created_at: DateTime<Utc>,
    ) -> Self {
        Self {
            snapshot_id: MailSnapshotId::generate(),
            agent_user_id: agent,
            channel_id,
            message_id: message.id.clone(),
            subject: capped(&one_line(&message.subject), MAX_SNAPSHOT_SUBJECT_CHARS),
            from: capped(message.from.trim(), MAX_SNAPSHOT_ADDRESS_CHARS),
            to: message
                .to
                .iter()
                .take(MAX_SNAPSHOT_RECIPIENTS)
                .map(|address| capped(address.trim(), MAX_SNAPSHOT_ADDRESS_CHARS))
                .collect(),
            date: message.created_at,
            excerpt: excerpt(message.text_body.as_deref().unwrap_or_default()),
            attachment_count: message.attachment_count,
            created_at,
        }
    }
}

fn internal<Error: std::error::Error + Send + Sync + 'static>(error: Error) -> AgentMailboxError {
    AgentMailboxError::Internal(rootcause::Report::new(error).into_dynamic())
}

/// Taking and reading snapshots.
pub struct MailSnapshots<Mail, Snapshots, Channels> {
    mail: Mail,
    snapshots: Snapshots,
    channels: Channels,
}

impl<Mail, Snapshots, Channels> MailSnapshots<Mail, Snapshots, Channels>
where
    Mail: OwnMail,
    Snapshots: MailSnapshotRepository,
    Channels: ChannelParticipants,
{
    /// Compose the service.
    pub fn new(mail: Mail, snapshots: Snapshots, channels: Channels) -> Self {
        Self {
            mail,
            snapshots,
            channels,
        }
    }

    /// Snapshot one message in the agent's own mailbox for a channel the
    /// agent is in. Safe to repeat: the same agent, message and channel
    /// answer the snapshot already taken, unchanged.
    #[tracing::instrument(
        name = "agent_mailbox.snapshot",
        skip_all,
        fields(
            channel_id = %channel_id,
            agent_mailbox.snapshot_id = tracing::field::Empty,
            agent_mailbox.snapshot_created = tracing::field::Empty,
            agent_mailbox.excerpt_chars = tracing::field::Empty,
            agent_mailbox.recipient_count = tracing::field::Empty,
        ),
        err
    )]
    pub async fn take(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
        channel_id: Uuid,
    ) -> Result<StoredSnapshot, AgentMailboxError> {
        let found = self.mail.read_own_message(agent, message).await?;

        // Only into a channel the agent is in: a card it could not post
        // there is one nobody there should read.
        let in_channel = self
            .channels
            .is_participant(channel_id, agent)
            .await
            .map_err(internal)?;
        if !in_channel {
            return Err(AgentMailboxError::NotInChannel);
        }

        let snapshot = MailSnapshot::of(&found, agent.clone().into_owned(), channel_id, Utc::now());
        let span = tracing::Span::current();
        span.record(
            "agent_mailbox.excerpt_chars",
            snapshot.excerpt.chars().count(),
        );
        span.record("agent_mailbox.recipient_count", snapshot.to.len());

        let stored = self.snapshots.store(&snapshot).await.map_err(internal)?;
        span.record(
            "agent_mailbox.snapshot_id",
            tracing::field::display(stored.id().0),
        );
        span.record(
            "agent_mailbox.snapshot_created",
            matches!(stored, StoredSnapshot::Created(_)),
        );
        Ok(stored)
    }

    /// One snapshot, for a viewer in its channel. `NotFound` for anyone
    /// else, so nobody outside the channel learns it exists.
    #[tracing::instrument(
        name = "agent_mailbox.read_snapshot",
        skip_all,
        fields(agent_mailbox.snapshot_id = %id.0),
        err
    )]
    pub async fn read(
        &self,
        viewer: &MacroUserIdStr<'_>,
        id: MailSnapshotId,
    ) -> Result<MailSnapshot, AgentMailboxError> {
        let snapshot = self
            .snapshots
            .snapshot(id)
            .await
            .map_err(internal)?
            .ok_or(AgentMailboxError::NotFound)?;
        let in_channel = self
            .channels
            .is_participant(snapshot.channel_id, viewer)
            .await
            .map_err(internal)?;
        if !in_channel {
            return Err(AgentMailboxError::NotFound);
        }
        Ok(snapshot)
    }
}

/// The snapshot use cases the routes call.
pub trait MailSnapshotUseCases: Send + Sync + 'static {
    /// See [`MailSnapshots::take`].
    fn take(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
        channel_id: Uuid,
    ) -> impl Future<Output = Result<StoredSnapshot, AgentMailboxError>> + Send;

    /// See [`MailSnapshots::read`].
    fn read(
        &self,
        viewer: &MacroUserIdStr<'_>,
        id: MailSnapshotId,
    ) -> impl Future<Output = Result<MailSnapshot, AgentMailboxError>> + Send;
}

impl<Mail, Snapshots, Channels> MailSnapshotUseCases for MailSnapshots<Mail, Snapshots, Channels>
where
    Mail: OwnMail,
    Snapshots: MailSnapshotRepository,
    Channels: ChannelParticipants,
{
    async fn take(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
        channel_id: Uuid,
    ) -> Result<StoredSnapshot, AgentMailboxError> {
        MailSnapshots::take(self, agent, message, channel_id).await
    }

    async fn read(
        &self,
        viewer: &MacroUserIdStr<'_>,
        id: MailSnapshotId,
    ) -> Result<MailSnapshot, AgentMailboxError> {
        MailSnapshots::read(self, viewer, id).await
    }
}

impl<Repository, Provider, Directory, Rollout, Changes> OwnMail
    for AgentMailboxService<Repository, Provider, Directory, Rollout, Changes>
where
    Repository: AgentMailboxRepository,
    Provider: MailProvider,
    Directory: AgentDirectory,
    Rollout: TeammatesRollout,
    Changes: MailChanges,
{
    async fn read_own_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> Result<MailMessage, AgentMailboxError> {
        self.read_message(agent, message).await
    }
}

/// The service shared, as email_service holds it.
impl<Mail: OwnMail> OwnMail for std::sync::Arc<Mail> {
    async fn read_own_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> Result<MailMessage, AgentMailboxError> {
        self.as_ref().read_own_message(agent, message).await
    }
}
