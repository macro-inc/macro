//! The mailbox, its pages and its messages. Messages are normalized records
//! keyed by the agent and the provider's message id; mailbox setup and pages
//! are embedded.

use std::sync::Arc;

use async_graphql::{Context, Enum, ID, Object, SimpleObject};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use team_agents::domain::oversight::{
    InjectionRisk, TeamAgentMail, TeamAgentMailCursor, TeamAgentMailDirection, TeamAgentMailEntry,
    TeamAgentMailSendState, TeamAgentMailbox, TeamAgentMailboxFailure, TeamAgentMailboxSetup,
};
use tokio::sync::OnceCell;

use crate::{TeamAgentMailGraphqlContext, coded, hidden_or_error};

/// Whether the agent received a message or sent it.
#[derive(Enum, Copy, Clone, Debug, PartialEq, Eq)]
#[graphql(name = "TeamAgentMailDirection")]
pub enum GraphqlTeamAgentMailDirection {
    /// Received by the agent.
    Inbound,
    /// Sent by the agent.
    Outbound,
}

impl From<TeamAgentMailDirection> for GraphqlTeamAgentMailDirection {
    fn from(direction: TeamAgentMailDirection) -> Self {
        match direction {
            TeamAgentMailDirection::Inbound => Self::Inbound,
            TeamAgentMailDirection::Outbound => Self::Outbound,
        }
    }
}

/// Where a message the agent sent stands.
#[derive(Enum, Copy, Clone, Debug, PartialEq, Eq)]
#[graphql(name = "TeamAgentMailSendState")]
pub enum GraphqlTeamAgentMailSendState {
    /// Past a send cap; goes out at its `sendAt`.
    Queued,
    /// Going out now; it can no longer be cancelled.
    Sending,
    /// The provider accepted it.
    Sent,
    /// The provider refused it for good.
    Failed,
}

impl From<TeamAgentMailSendState> for GraphqlTeamAgentMailSendState {
    fn from(state: TeamAgentMailSendState) -> Self {
        match state {
            TeamAgentMailSendState::Queued => Self::Queued,
            TeamAgentMailSendState::Sending => Self::Sending,
            TeamAgentMailSendState::Sent => Self::Sent,
            TeamAgentMailSendState::Failed => Self::Failed,
        }
    }
}

/// The mail provider's prompt-injection verdict; advisory, pattern-based.
#[derive(Enum, Copy, Clone, Debug, PartialEq, Eq)]
#[graphql(name = "TeamAgentMailInjectionRisk")]
pub enum GraphqlTeamAgentMailInjectionRisk {
    /// Nothing matched.
    None,
    /// Weak matches.
    Low,
    /// Several or stronger matches.
    Medium,
    /// Strong matches.
    High,
}

impl From<InjectionRisk> for GraphqlTeamAgentMailInjectionRisk {
    fn from(risk: InjectionRisk) -> Self {
        match risk {
            InjectionRisk::None => Self::None,
            InjectionRisk::Low => Self::Low,
            InjectionRisk::Medium => Self::Medium,
            InjectionRisk::High => Self::High,
        }
    }
}

/// Where making the agent's mailbox stands.
#[derive(Enum, Copy, Clone, Debug, PartialEq, Eq)]
#[graphql(name = "TeamAgentMailboxSetupState")]
pub enum GraphqlTeamAgentMailboxSetupState {
    /// The mailbox exists.
    Ready,
    /// It is being made; no attempt has failed yet.
    Pending,
    /// The last attempt failed; it is tried again at `retryAt`.
    Failed,
}

/// Why making the agent's mailbox failed.
#[derive(Enum, Copy, Clone, Debug, PartialEq, Eq)]
#[graphql(name = "TeamAgentMailboxFailure")]
pub enum GraphqlTeamAgentMailboxFailure {
    /// The mail provider account has no mailbox left.
    MailboxLimit,
    /// The mail provider could not be reached or failed.
    ProviderUnavailable,
    /// The mail provider refused the request.
    Rejected,
    /// The mail provider refused Macro's key.
    KeyRefused,
    /// Agent teammates are off for the agent's creator.
    TeammatesOff,
    /// Macro failed.
    Internal,
}

impl From<TeamAgentMailboxFailure> for GraphqlTeamAgentMailboxFailure {
    fn from(failure: TeamAgentMailboxFailure) -> Self {
        match failure {
            TeamAgentMailboxFailure::MailboxLimit => Self::MailboxLimit,
            TeamAgentMailboxFailure::ProviderUnavailable => Self::ProviderUnavailable,
            TeamAgentMailboxFailure::Rejected => Self::Rejected,
            TeamAgentMailboxFailure::KeyRefused => Self::KeyRefused,
            TeamAgentMailboxFailure::TeammatesOff => Self::TeammatesOff,
            TeamAgentMailboxFailure::Internal => Self::Internal,
        }
    }
}

/// Where making the mailbox stands; embedded in its mailbox.
#[derive(SimpleObject, Clone, Debug, PartialEq, Eq)]
#[graphql(name = "TeamAgentMailboxSetup")]
pub struct GraphqlTeamAgentMailboxSetup {
    /// Ready, being made, or failed.
    pub state: GraphqlTeamAgentMailboxSetupState,
    /// Why the last attempt failed; set only when it did.
    pub reason: Option<GraphqlTeamAgentMailboxFailure>,
    /// Attempts so far; set only after a failure.
    pub attempts: Option<u32>,
    /// When it is tried again; set only after a failure.
    pub retry_at: Option<DateTime<Utc>>,
}

impl From<TeamAgentMailboxSetup> for GraphqlTeamAgentMailboxSetup {
    fn from(setup: TeamAgentMailboxSetup) -> Self {
        match setup {
            TeamAgentMailboxSetup::Ready => Self {
                state: GraphqlTeamAgentMailboxSetupState::Ready,
                reason: None,
                attempts: None,
                retry_at: None,
            },
            TeamAgentMailboxSetup::Pending => Self {
                state: GraphqlTeamAgentMailboxSetupState::Pending,
                reason: None,
                attempts: None,
                retry_at: None,
            },
            TeamAgentMailboxSetup::Failed {
                reason,
                attempts,
                retry_at,
            } => Self {
                state: GraphqlTeamAgentMailboxSetupState::Failed,
                reason: Some(reason.into()),
                attempts: Some(attempts),
                retry_at: Some(retry_at),
            },
        }
    }
}

/// The viewer and the agent every lazy read is made for.
#[derive(Clone)]
pub(crate) struct Reader {
    pub(crate) viewer: MacroUserIdStr<'static>,
    pub(crate) agent: MacroUserIdStr<'static>,
}

/// An agent teammate's mailbox, as its team's admins see it.
pub struct GraphqlTeamAgentMailbox {
    pub(crate) reader: Reader,
    pub(crate) mailbox: TeamAgentMailbox,
}

/// An agent teammate's mailbox, as its team's admins see it.
#[Object(name = "TeamAgentMailbox")]
impl GraphqlTeamAgentMailbox {
    /// The agent's user id.
    async fn id(&self) -> ID {
        ID(self.reader.agent.as_ref().to_owned())
    }

    /// Its email address; null while it is being made.
    async fn address(&self) -> Option<&str> {
        self.mailbox.address.as_deref()
    }

    /// Set when a fake provider serves this deployment: no real mail moves.
    async fn notice(&self) -> Option<&str> {
        self.mailbox.notice.as_deref()
    }

    /// Where making it stands.
    async fn setup(&self) -> GraphqlTeamAgentMailboxSetup {
        self.mailbox.setup.clone().into()
    }

    /// A page of its messages, newest first, from Macro's index of the
    /// mailbox: received mail, sent mail, and sends queued past a cap or
    /// failed. `after` is the previous page's `nextCursor`.
    async fn messages(
        &self,
        ctx: &Context<'_>,
        after: Option<String>,
    ) -> async_graphql::Result<GraphqlTeamAgentMailPage> {
        let after = after.as_deref().map(decode_cursor).transpose()?;
        let reads = &ctx.data::<TeamAgentMailGraphqlContext>()?.0;
        let page = match reads
            .index(self.reader.viewer.clone(), self.reader.agent.clone(), after)
            .await
        {
            Ok(page) => page,
            Err(error) => {
                return hidden_or_error(error).map(|_: Option<()>| GraphqlTeamAgentMailPage {
                    messages: Vec::new(),
                    next_cursor: None,
                });
            }
        };
        Ok(GraphqlTeamAgentMailPage {
            messages: page
                .messages
                .into_iter()
                .map(|entry| GraphqlTeamAgentMailMessage::new(self.reader.clone(), entry))
                .collect(),
            next_cursor: page.next.as_ref().map(encode_cursor),
        })
    }
}

/// A page of an agent's messages, newest first.
#[derive(SimpleObject)]
#[graphql(name = "TeamAgentMailPage")]
pub struct GraphqlTeamAgentMailPage {
    /// Newest first.
    pub messages: Vec<GraphqlTeamAgentMailMessage>,
    /// Pass as `after` for the next page; null on the last.
    pub next_cursor: Option<String>,
}

/// One message of an agent's mailbox. Its content is untrusted mail: render
/// the HTML bodies only through the email renderer with remote images
/// blocked.
pub struct GraphqlTeamAgentMailMessage {
    reader: Reader,
    entry: TeamAgentMailEntry,
    /// The full index entry, read once when a page left out the text body.
    full: Arc<OnceCell<Option<TeamAgentMailEntry>>>,
    /// The provider's read with the HTML bodies, read once if asked for.
    html: Arc<OnceCell<Option<TeamAgentMail>>>,
}

impl GraphqlTeamAgentMailMessage {
    pub(crate) fn new(reader: Reader, entry: TeamAgentMailEntry) -> Self {
        Self {
            reader,
            entry,
            full: Arc::new(OnceCell::new()),
            html: Arc::new(OnceCell::new()),
        }
    }

    async fn text(&self, ctx: &Context<'_>) -> async_graphql::Result<Option<String>> {
        if let Some(text) = &self.entry.text_body {
            return Ok(Some(text.clone()));
        }
        let full = self
            .full
            .get_or_try_init(|| async {
                let reads = &ctx.data::<TeamAgentMailGraphqlContext>()?.0;
                match reads
                    .entry(
                        self.reader.viewer.clone(),
                        self.reader.agent.clone(),
                        self.entry.message_id.clone(),
                    )
                    .await
                {
                    Ok(entry) => Ok(Some(entry)),
                    Err(error) => hidden_or_error(error),
                }
            })
            .await?;
        Ok(full.as_ref().and_then(|entry| entry.text_body.clone()))
    }

    async fn provider_read(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<&TeamAgentMail>> {
        // A send still queued has no provider message yet.
        if self.entry.send_state == Some(TeamAgentMailSendState::Queued)
            || self.entry.send_state == Some(TeamAgentMailSendState::Sending)
            || self.entry.send_state == Some(TeamAgentMailSendState::Failed)
        {
            return Ok(None);
        }
        let read = self
            .html
            .get_or_try_init(|| async {
                let reads = &ctx.data::<TeamAgentMailGraphqlContext>()?.0;
                match reads
                    .html(
                        self.reader.viewer.clone(),
                        self.reader.agent.clone(),
                        self.entry.message_id.clone(),
                    )
                    .await
                {
                    Ok(mail) => Ok(Some(mail)),
                    Err(error) => hidden_or_error(error),
                }
            })
            .await?;
        Ok(read.as_ref())
    }
}

/// One message of an agent teammate's mailbox. Its content is untrusted
/// mail: render the HTML bodies only through the email renderer with remote
/// images blocked.
#[Object(name = "TeamAgentMailMessage")]
impl GraphqlTeamAgentMailMessage {
    /// Global identity: the agent and the provider's message id. A queued
    /// send gets a new id when it goes out.
    async fn id(&self) -> ID {
        message_key(&self.reader.agent, &self.entry.message_id)
    }

    /// The agent whose mailbox holds it.
    async fn agent_id(&self) -> ID {
        ID(self.reader.agent.as_ref().to_owned())
    }

    /// The provider's id; `queued-…` for a send that has not gone out.
    async fn message_id(&self) -> &str {
        &self.entry.message_id
    }

    /// The conversation it belongs to.
    async fn thread_id(&self) -> Option<&str> {
        self.entry.thread_id.as_deref()
    }

    /// Received or sent.
    async fn direction(&self) -> GraphqlTeamAgentMailDirection {
        self.entry.direction.into()
    }

    /// Sender address.
    async fn from(&self) -> &str {
        &self.entry.from
    }

    /// Recipient addresses.
    async fn to(&self) -> &[String] {
        &self.entry.to
    }

    /// Copied addresses.
    async fn cc(&self) -> &[String] {
        &self.entry.cc
    }

    /// Subject line.
    async fn subject(&self) -> &str {
        &self.entry.subject
    }

    /// The body's first line, short.
    async fn preview(&self) -> &str {
        &self.entry.preview
    }

    /// When it was received or sent.
    async fn at(&self) -> DateTime<Utc> {
        self.entry.at
    }

    /// The provider's prompt-injection verdict.
    async fn injection_risk(&self) -> GraphqlTeamAgentMailInjectionRisk {
        self.entry.injection_risk.into()
    }

    /// On mail the agent sent: queued, sending, sent or failed. Null on mail
    /// it received.
    async fn send_state(&self) -> Option<GraphqlTeamAgentMailSendState> {
        self.entry.send_state.map(Into::into)
    }

    /// For a queued send: when it is due to go out.
    async fn send_at(&self) -> Option<DateTime<Utc>> {
        self.entry.send_at
    }

    /// The plain-text body. Read when asked for, so select it only for a
    /// message being opened.
    async fn text_body(&self, ctx: &Context<'_>) -> async_graphql::Result<Option<String>> {
        self.text(ctx).await
    }

    /// The HTML body, sanitized, when the provider has one; untrusted HTML.
    /// Read from the provider when asked for, so select it only for a
    /// message being opened.
    async fn html_body(&self, ctx: &Context<'_>) -> async_graphql::Result<Option<String>> {
        Ok(self
            .provider_read(ctx)
            .await?
            .and_then(|mail| mail.html_body.clone()))
    }

    /// `htmlBody` without the quoted thread, so the renderer can fold it.
    async fn replyless_html_body(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<String>> {
        Ok(self
            .provider_read(ctx)
            .await?
            .and_then(|mail| mail.replyless_html_body.clone()))
    }
}

/// The GraphQL type of a message, as a normalized cache names it.
pub(crate) const MESSAGE_TYPE: &str = "TeamAgentMailMessage";

/// A message's global id: the agent and its provider id, opaque.
pub(crate) fn message_key(agent: &MacroUserIdStr<'_>, message_id: &str) -> ID {
    let pair = serde_json::json!([agent.as_ref(), message_id]).to_string();
    ID(URL_SAFE_NO_PAD.encode(pair))
}

/// The agent and provider id a message's global id names.
pub(crate) fn parse_message_key(id: &str) -> Option<(MacroUserIdStr<'static>, String)> {
    let bytes = URL_SAFE_NO_PAD.decode(id).ok()?;
    let (agent, message_id): (String, String) = serde_json::from_slice(&bytes).ok()?;
    let agent = MacroUserIdStr::parse_from_str(&agent).ok()?.into_owned();
    Some((agent, message_id))
}

fn encode_cursor(cursor: &TeamAgentMailCursor) -> String {
    URL_SAFE_NO_PAD.encode(serde_json::to_string(cursor).unwrap_or_default())
}

fn decode_cursor(cursor: &str) -> async_graphql::Result<TeamAgentMailCursor> {
    URL_SAFE_NO_PAD
        .decode(cursor)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .ok_or_else(|| coded("invalid cursor", "BAD_USER_INPUT", false))
}
