//! Orchestration for evaluating one posted message.

use super::conversations::{ConversationDecision, ConversationRouting};
use std::collections::HashSet;
use std::sync::Arc;

#[cfg(test)]
mod test;

#[cfg(feature = "admission")]
use ai_billing::{AiAdmissionService, AiFeature, DisabledAiAdmissionService};

use crate::domain::text_mentions::{NoTextMentions, TextMentionRollout};
use agent_session::domain::error::Result;
use agent_session::domain::model::{AgentSession, AgentSessionId, ThreadSession};
use agent_session::domain::ports::AgentSessionRepo;
use bot_id::BotId;
use bots::domain::models::{Agent, AgentChannelScope, Bot, BotKind, BotOwner};
use entity_access::domain::models::EntityAccessReceipt;
use messages::domain::mentions::{TextHandles, bot_mention_ids, text_mentioned_bot_ids};
use messages::domain::service::MessageWrite;
use messages::domain::{events::MessagePostedMetadata, models::MessageParent};

use channel_sender::ChannelSender;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;

use crate::domain::broker_events::{ThreadMessageKind, TriggerDecision};
use crate::domain::thread_window::{ThreadMessage, render_transcript, thread_window};
use crate::domain::yield_event::{
    AgentSessionEventDecision, NoEventReason, PotentialTriggerEvent, is_own_message, yield_event,
};
use messages::domain::agent_hops::{MAX_AGENT_HOPS, agent_hops};

/// Messages kept either side of a point where the agent spoke or was spoken to.
/// Wide enough to carry the exchange around it, narrow enough that a long
/// thread does not become mostly unrelated chatter.
const WINDOW_RADIUS: usize = 4;

/// Ceiling on transcript length, keeping the most recent messages. A judgement
/// about the newest message rarely turns on what happened dozens of messages
/// ago, and the judge reads a bounded input.
const TRANSCRIPT_CAP: usize = 40;

/// The judge's probability at or above which a message counts as addressed to
/// an agent.
const ADDRESSED_THRESHOLD: f32 = 0.5;

/// Who the judge is told posted a message whose author has no name on record.
const UNNAMED_AUTHOR: &str = "someone";

/// Bot facts required to decide whether a mention may start an agent session.
#[cfg_attr(test, mockall::automock)]
pub trait AgentBotLookup: Send + Sync + 'static {
    /// Get an active persisted agent by bot id.
    fn get_agent(&self, bot_id: BotId) -> impl Future<Output = Result<Option<Agent>>> + Send;

    /// Get an active bot, including a fixed system bot, by id.
    fn get_bot(&self, bot_id: BotId) -> impl Future<Output = Result<Option<Bot>>> + Send;
}

/// Team-membership facts, for agents shared with their owning team.
///
/// Its own port rather than a bot fact: membership belongs to the teams
/// domain, and the trigger domain only ever asks this one question of it.
#[cfg_attr(test, mockall::automock)]
pub trait TeamMembershipLookup: Send + Sync + 'static {
    /// Check whether a user belongs to a team.
    fn user_has_team(
        &self,
        caller: MacroUserIdStr<'static>,
        team_id: Uuid,
    ) -> impl Future<Output = Result<bool>> + Send;
}

/// Channel-participation facts, for agents scoped to selected channels.
///
/// Its own port rather than a bot fact: participation belongs to the channels
/// domain, and the trigger domain only ever asks this one question of it.
#[cfg_attr(test, mockall::automock)]
pub trait ChannelParticipationLookup: Send + Sync + 'static {
    /// Check whether a bot is an active channel participant.
    fn bot_active_in_channel(
        &self,
        channel_id: Uuid,
        bot_id: BotId,
    ) -> impl Future<Output = Result<bool>> + Send;
}

/// The leading reply-target of an explicit reply: who the author answered,
/// and which message they pointed at.
#[derive(Debug, Clone, PartialEq, Eq)]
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

/// Extracts the leading reply-target from markdown composed as an explicit
/// reply: a `ReplyTargetNode` followed by the author's response.
#[cfg_attr(test, mockall::automock)]
pub trait ExplicitReplyExtractor: Send + Sync + 'static {
    /// The leading reply-target when this markdown is an explicit reply.
    fn extract_explicit_reply(
        &self,
        markdown: &str,
    ) -> impl Future<Output = Result<Option<ExtractedExplicitReply>>> + Send;
}

/// A current invocation capability binding the actor, parent, and thread root.
/// It is minted again when evaluating queued work, rather than persisted in events.
#[derive(Debug, Clone)]
pub struct AuthorizedInvocation {
    access: EntityAccessReceipt<MessageWrite>,
    root_id: Uuid,
}

impl AuthorizedInvocation {
    /// Bind a verified posting capability on the parent to the thread it invokes in.
    #[must_use]
    pub fn new(access: EntityAccessReceipt<MessageWrite>, root_id: Uuid) -> Self {
        Self { access, root_id }
    }

    /// The actor's verified capability on the parent.
    #[must_use]
    pub fn access(&self) -> &EntityAccessReceipt<MessageWrite> {
        &self.access
    }

    /// The thread root the invocation is bound to.
    #[must_use]
    pub fn root_id(&self) -> Uuid {
        self.root_id
    }
}

/// Reads whole threads, so an unmentioned message can be judged against the
/// conversation it landed in.
#[cfg_attr(test, mockall::automock)]
pub trait ThreadHistory: Send + Sync + 'static {
    /// Recheck that the invoking user may still write to this conversation.
    fn authorize_invocation(
        &self,
        user: &MacroUserIdStr<'static>,
        parent: &MessageParent,
        root_id: Uuid,
    ) -> impl Future<Output = Result<Option<AuthorizedInvocation>>> + Send;
    /// Live history from the exact origin covered by the invocation capability.
    fn thread_messages(
        &self,
        invocation: &AuthorizedInvocation,
    ) -> impl Future<Output = Result<Vec<ThreadMessage>>> + Send;
}

/// Judges which, if any, of the live agents in a thread an unmentioned
/// message is addressed to.
#[cfg_attr(test, mockall::automock)]
pub trait ImplicitTriggerJudge: Send + Sync + 'static {
    /// For each of the `agents` live in the thread, the probability from 0 to
    /// 1 that the message is directed at it, in order. `transcript` is the
    /// thread around the agents' participation, labelling them `agent 1` to
    /// `agent {agents}` with their names; empty when the thread could not be
    /// read. `author` names whoever posted the message.
    fn addressee_probabilities(
        &self,
        posted: &MessagePostedMetadata,
        transcript: &str,
        author: &str,
        agents: usize,
    ) -> impl Future<Output = Result<Vec<f32>>> + Send;
}

/// For hosts without a judge: no unmentioned message is routed by inference.
impl<J: ImplicitTriggerJudge> ImplicitTriggerJudge for Option<J> {
    async fn addressee_probabilities(
        &self,
        posted: &MessagePostedMetadata,
        transcript: &str,
        author: &str,
        agents: usize,
    ) -> Result<Vec<f32>> {
        match self {
            Some(judge) => {
                judge
                    .addressee_probabilities(posted, transcript, author, agents)
                    .await
            }
            None => Ok(vec![0.0; agents]),
        }
    }
}

/// Looks up the session context for a message and evaluates its trigger rule.
pub struct AgentTriggerService<Repo, Bots, Teams, Channels, Replies, Judge, History> {
    sessions: Repo,
    bots: Bots,
    teams: Teams,
    channels: Channels,
    replies: Replies,
    judge: Judge,
    history: History,
    conversations: Option<Arc<dyn ConversationRouting>>,
    text_mentions: Arc<dyn TextMentionRollout>,
    #[cfg(feature = "admission")]
    admission: Arc<dyn AiAdmissionService>,
}

impl<Repo, Bots, Teams, Channels, Replies, Judge, History>
    AgentTriggerService<Repo, Bots, Teams, Channels, Replies, Judge, History>
where
    Repo: AgentSessionRepo,
    Bots: AgentBotLookup,
    Teams: TeamMembershipLookup,
    Channels: ChannelParticipationLookup,
    Replies: ExplicitReplyExtractor,
    Judge: ImplicitTriggerJudge,
    History: ThreadHistory,
{
    /// Creates a trigger service backed by session, bot, membership, and
    /// participation lookups.
    pub fn new(
        sessions: Repo,
        bots: Bots,
        teams: Teams,
        channels: Channels,
        replies: Replies,
        judge: Judge,
        history: History,
    ) -> Self {
        Self {
            sessions,
            bots,
            teams,
            channels,
            replies,
            judge,
            history,
            conversations: None,
            text_mentions: Arc::new(NoTextMentions),
            #[cfg(feature = "admission")]
            admission: Arc::new(DisabledAiAdmissionService),
        }
    }

    /// Route channels where an agent converses before interpreting mentions
    /// or thread replies.
    pub fn with_conversations(mut self, router: Arc<dyn ConversationRouting>) -> Self {
        self.conversations = Some(router);
        self
    }

    /// Let typed `@handle`s reach the bots `rollout` allows. Without it only
    /// chips start sessions.
    pub fn with_text_mentions(mut self, rollout: Arc<dyn TextMentionRollout>) -> Self {
        self.text_mentions = rollout;
        self
    }

    /// Configure admission for implicit classification, including image captions.
    /// Explicit mentions and deterministic reply routing are admitted downstream.
    #[cfg(feature = "admission")]
    pub fn with_admission(mut self, admission: Arc<dyn AiAdmissionService>) -> Self {
        self.admission = admission;
        self
    }

    /// Whether `posted` may address `bot_id` under the bot's current scope.
    ///
    /// System agents are global. Persisted all-channel agents are private to
    /// their owner or shared with their owning team. Selected agents and
    /// legacy agent-backed bots use explicit channel participation.
    async fn agent_is_available(
        &self,
        posted: &MessagePostedMetadata,
        bot_id: BotId,
    ) -> Result<bool> {
        let Some(caller) = posted.invoking_user() else {
            return Ok(false);
        };

        self.agent_is_available_for(&caller, &posted.parent, bot_id)
            .await
    }

    async fn agent_is_available_for(
        &self,
        caller: &MacroUserIdStr<'static>,
        parent: &MessageParent,
        bot_id: BotId,
    ) -> Result<bool> {
        if let Some(agent) = self.bots.get_agent(bot_id).await? {
            if !agent.bot.has_agent {
                return Ok(false);
            }
            // Channel selection restricts channel placement. Other conversations,
            // including call chat, require ownership or team membership and are
            // bounded by the invoking user's parent access at execution time.
            let channel_id = match parent {
                MessageParent::Channel(channel_id) => channel_id,
                MessageParent::Document(_)
                | MessageParent::Initiative(_)
                | MessageParent::CrmCompany(_)
                | MessageParent::CrmContact(_)
                | MessageParent::Call(_) => {
                    return self.owner_allows(caller, agent.bot.owner.as_ref()).await;
                }
            };
            return match agent.channel_scope {
                AgentChannelScope::All => match agent.bot.owner {
                    Some(BotOwner::User { user_id }) => Ok(user_id == caller.as_ref()),
                    Some(BotOwner::Team { team_id }) => {
                        self.teams.user_has_team(caller.clone(), team_id).await
                    }
                    None => Ok(false),
                },
                AgentChannelScope::Selected => {
                    self.channels
                        .bot_active_in_channel(*channel_id, bot_id)
                        .await
                }
            };
        }

        let Some(bot) = self.bots.get_bot(bot_id).await? else {
            return Ok(false);
        };
        if !bot.has_agent {
            return Ok(false);
        }
        match bot.kind {
            BotKind::System => Ok(true),
            BotKind::Owned => match parent {
                MessageParent::Channel(channel_id) => {
                    self.channels
                        .bot_active_in_channel(*channel_id, bot_id)
                        .await
                }
                MessageParent::Document(_)
                | MessageParent::Initiative(_)
                | MessageParent::CrmCompany(_)
                | MessageParent::CrmContact(_)
                | MessageParent::Call(_) => self.owner_allows(caller, bot.owner.as_ref()).await,
            },
        }
    }

    /// Recheck task access and agent ownership before an assignment starts work.
    pub async fn authorize_task_assignment(
        &self,
        caller: &MacroUserIdStr<'static>,
        parent: &MessageParent,
        root_id: Uuid,
        bot_id: BotId,
    ) -> Result<Option<AuthorizedInvocation>> {
        if !matches!(parent, MessageParent::Document(_))
            || !self.agent_is_available_for(caller, parent, bot_id).await?
        {
            return Ok(None);
        }
        self.history
            .authorize_invocation(caller, parent, root_id)
            .await
    }

    /// Whether this assignment's discussion already has a session for the agent.
    pub async fn assignment_has_session(&self, root_id: Uuid, bot_id: BotId) -> Result<bool> {
        Ok(matches!(
            self.sessions
                .find_for_thread(Some(root_id), Some(bot_id))
                .await?,
            ThreadSession::CreatedFromThread(_)
        ))
    }

    async fn owner_allows(
        &self,
        caller: &MacroUserIdStr<'static>,
        owner: Option<&BotOwner>,
    ) -> Result<bool> {
        match owner {
            Some(BotOwner::User { user_id }) => Ok(user_id == caller.as_ref()),
            Some(BotOwner::Team { team_id }) => {
                self.teams.user_has_team(caller.clone(), *team_id).await
            }
            None => Ok(false),
        }
    }

    /// The invoking user's current capability on the message's conversation,
    /// for reading it as context. `None` when nobody invoked it or they may no
    /// longer write there.
    pub async fn invocation(
        &self,
        posted: &MessagePostedMetadata,
    ) -> Result<Option<AuthorizedInvocation>> {
        let Some(user) = posted.invoking_user() else {
            return Ok(None);
        };
        self.history
            .authorize_invocation(&user, &posted.parent, posted.root_id())
            .await
    }

    /// Whether a bot's message stays within [`MAX_AGENT_HOPS`] of the last
    /// person in its thread. Checked before any routing or judging, explicit
    /// or implicit. An unreadable thread counts as over the limit: an agent
    /// loop is worse than one missed handoff.
    async fn within_hop_limit(
        &self,
        posted: &MessagePostedMetadata,
        invocation: &AuthorizedInvocation,
    ) -> bool {
        let messages = match self.history.thread_messages(invocation).await {
            Ok(messages) => messages,
            Err(error) => {
                tracing::warn!(error = ?error, "thread read failed; not counting agent hops");
                return false;
            }
        };
        let senders: Vec<&ChannelSender<'static>> = messages
            .iter()
            .take_while(|message| message.id != posted.message_id)
            .map(|message| &message.sender)
            .chain(std::iter::once(&posted.sender))
            .collect();
        let hops = agent_hops(senders.into_iter());
        if hops > MAX_AGENT_HOPS {
            tracing::info!(
                message_id = %posted.message_id,
                hops,
                "agent message exceeds the hop limit; not triggering another agent"
            );
            return false;
        }
        true
    }

    /// Evaluates a posted message for every mentioned bot.
    #[tracing::instrument(err, skip(self, posted), fields(
        parent = ?posted.parent,
        message_id = %posted.message_id,
        thread_id = ?posted.thread_id,
        message.scope = tracing::field::Empty,
        agent.mention.bot_count = tracing::field::Empty,
        agent.trigger.inferred.outcome = tracing::field::Empty,
        agent.trigger.inferred.agent_count = tracing::field::Empty,
        agent.trigger.inferred.probabilities = tracing::field::Empty,
        agent.trigger.inferred.top_probability = tracing::field::Empty,
        agent.trigger.inferred.threshold = tracing::field::Empty,
        agent.trigger.inferred.bot_id = tracing::field::Empty,
    ))]
    pub async fn evaluate(
        &self,
        posted: &MessagePostedMetadata,
        text_handles: TextHandles,
    ) -> Result<Vec<TriggerDecision>> {
        let Some(user) = posted.invoking_user() else {
            return Ok(Vec::new());
        };
        let Some(invocation) = self
            .history
            .authorize_invocation(&user, &posted.parent, posted.root_id())
            .await?
        else {
            return Ok(Vec::new());
        };
        if posted.sender.as_bot().is_some() && !self.within_hop_limit(posted, &invocation).await {
            return Ok(Vec::new());
        }
        if let Some(router) = &self.conversations {
            match router.evaluate(posted).await? {
                ConversationDecision::NotConversation => {}
                ConversationDecision::Unavailable => return Ok(Vec::new()),
                ConversationDecision::Deliver(decisions) => return Ok(decisions),
            }
        }
        let mut mentioned = self.mentioned_bots(posted, text_handles, &user).await;
        mentioned.sort_by_key(ToString::to_string);
        tracing::Span::current().record(
            "message.scope",
            if posted.thread_id.is_some() {
                "thread"
            } else {
                "root"
            },
        );
        tracing::Span::current().record("agent.mention.bot_count", mentioned.len());
        let mut seen_sessions = HashSet::new();
        let mut events = Vec::new();

        if mentioned.is_empty() {
            if let Some(event) = self.evaluate_bot(posted, None, &mut seen_sessions).await? {
                events.push(event);
            } else if let Some(event) = self.evaluate_implicit(posted, &user, &invocation).await? {
                events.push(event);
            }
            return Ok(events);
        }

        for bot_id in mentioned {
            if let Some(event) = self
                .evaluate_bot(posted, Some(bot_id), &mut seen_sessions)
                .await?
            {
                events.push(event);
            }
        }

        Ok(events)
    }

    /// The post's chips, then the bots it names by a typed handle that
    /// `user` is in the rollout of.
    async fn mentioned_bots(
        &self,
        posted: &MessagePostedMetadata,
        text_handles: TextHandles,
        user: &MacroUserIdStr<'static>,
    ) -> Vec<BotId> {
        let mut mentioned = bot_mention_ids(&posted.mentions);
        for bot in text_mentioned_bot_ids(posted, text_handles) {
            if !mentioned.contains(&bot) && self.text_mentions.reaches(user, bot).await {
                mentioned.push(bot);
            }
        }
        mentioned
    }

    #[tracing::instrument(
        err,
        skip(self, posted, seen_sessions),
        fields(
            parent = ?posted.parent,
            message_id = %posted.message_id,
            bot_id = ?mentioned_bot,
            agent.trigger.outcome = tracing::field::Empty,
        )
    )]
    async fn evaluate_bot(
        &self,
        posted: &MessagePostedMetadata,
        mentioned_bot: Option<BotId>,
        seen_sessions: &mut HashSet<AgentSessionId>,
    ) -> Result<Option<TriggerDecision>> {
        let existing = self
            .sessions
            .find_for_thread(posted.thread_id, mentioned_bot)
            .await?;
        if let ThreadSession::CreatedFromThread(session) = &existing
            && (session.thread_parent.as_ref() != Some(&posted.parent)
                || session.thread_id != posted.thread_id)
        {
            return Ok(None);
        }
        if let Some(session_id) = session_id(&existing)
            && !seen_sessions.insert(session_id)
        {
            let reason = NoEventReason::DuplicateSession { session_id };
            tracing::Span::current().record("agent.trigger.outcome", reason.as_ref());
            log_no_event(posted, mentioned_bot, reason);
            return Ok(None);
        }
        let bot = match &existing {
            ThreadSession::CreatedFromThread(session) => Some(session.bot_id),
            ThreadSession::None => mentioned_bot,
        };
        let available = match bot {
            Some(bot_id) => self.agent_is_available(posted, bot_id).await?,
            None => false,
        };

        let message = PotentialTriggerEvent::Thread {
            posted,
            existing: &existing,
            mentioned_bot,
        };
        match yield_event(&message, available) {
            AgentSessionEventDecision::Event(event) => {
                let outcome = match existing {
                    ThreadSession::None => "top_level_mentioned",
                    ThreadSession::CreatedFromThread(_) => "mention_thread",
                };
                tracing::Span::current().record("agent.trigger.outcome", outcome);
                Ok(Some(event))
            }
            AgentSessionEventDecision::NoEvent(reason) => {
                tracing::Span::current().record("agent.trigger.outcome", reason.as_ref());
                log_no_event(posted, mentioned_bot, reason);
                Ok(None)
            }
        }
    }

    /// Evaluates an unmentioned message against the sessions rooted at its
    /// thread: an explicit reply that targets a live session's bot, or that
    /// session's originating message, is forwarded outright. Anything else
    /// only when the judge reads it as addressed to exactly one live agent.
    ///
    /// When the judge reads the message as addressed to several agents, it
    /// goes to none: picking one would route on nothing the author meant.
    ///
    /// Extractor and judge failures are treated as "no" rather than propagated:
    /// implicit triggering is best-effort, and an outage must not wedge the
    /// message stream or fabricate forwards.
    ///
    /// A bot's message is judged like anyone's, but never against the bot's
    /// own session; the hop limit has already bounded agent chains.
    ///
    /// Every judged message records its outcome, the judge's probabilities
    /// and the threshold on the `evaluate` span and in one log event, so
    /// inferred replies can be counted and the threshold tuned from data.
    async fn evaluate_implicit(
        &self,
        posted: &MessagePostedMetadata,
        _user: &MacroUserIdStr<'static>,
        invocation: &AuthorizedInvocation,
    ) -> Result<Option<TriggerDecision>> {
        let Some(thread_id) = posted.thread_id else {
            return Ok(None);
        };
        let mut candidates = Vec::new();
        for session in self.sessions.find_all_for_thread(thread_id).await? {
            if session.thread_parent.as_ref() == Some(&posted.parent)
                && session.thread_id == Some(thread_id)
                && !is_own_message(session.bot_id, &posted.sender)
                && self.agent_is_available(posted, session.bot_id).await?
            {
                candidates.push(session);
            }
        }

        if !candidates.is_empty()
            && let Some(session) = self.explicit_reply_session(posted, &candidates).await
        {
            // The reply-target says who it answers on its face, so it needs no
            // thread read at all.
            tracing::Span::current().record("agent.trigger.inferred.outcome", "explicit_reply");
            return Ok(Some(thread_event(
                session,
                ThreadMessageKind::ExplicitReply,
                None,
                posted,
            )));
        }

        if candidates.is_empty() {
            return Ok(None);
        }

        // The judge may caption attachments before classifying. Admit the whole
        // optional operation before entering that port, never retrying through a
        // different model on rejection. Returning no event preserves broker ack.
        #[cfg(feature = "admission")]
        if let Err(error) = self.admission.admit(_user, AiFeature::Automation).await {
            tracing::info!(code = error.code(), "skipping agent trigger inference");
            tracing::Span::current().record("agent.trigger.inferred.outcome", "not_admitted");
            return Ok(None);
        }

        let thread = self.transcript(posted, invocation, &candidates).await;
        let probabilities = self
            .addressee_probabilities(posted, &thread.transcript, &thread.author, candidates.len())
            .await;
        let addressee = addressed_candidate(&probabilities);
        let routed_to = match addressee {
            Addressee::One(index) => Some(candidates[index].bot_id),
            Addressee::None | Addressee::Several => None,
        };
        record_judgement(
            posted,
            &probabilities,
            &addressee,
            candidates.len(),
            routed_to,
        );

        match addressee {
            Addressee::One(index) => Ok(Some(thread_event(
                candidates.swap_remove(index),
                ThreadMessageKind::Inferred,
                probabilities.get(index).copied().map(confidence_percent),
                posted,
            ))),
            Addressee::None => {
                log_no_event(
                    posted,
                    None,
                    NoEventReason::NotAddressedToAgent {
                        candidates: candidates.len(),
                    },
                );
                Ok(None)
            }
            Addressee::Several => {
                log_no_event(
                    posted,
                    None,
                    NoEventReason::AmbiguousAgentSessions {
                        candidates: candidates.len(),
                    },
                );
                Ok(None)
            }
        }
    }

    /// The live session the extracted reply-target names: either its bot, or
    /// uniquely its originating message.
    async fn explicit_reply_session(
        &self,
        posted: &MessagePostedMetadata,
        candidates: &[AgentSession],
    ) -> Option<AgentSession> {
        let reply = self
            .replies
            .extract_explicit_reply(&posted.content)
            .await
            .inspect_err(|error| {
                tracing::warn!(
                    error = ?error,
                    "explicit reply extraction failed; treating as not a reply"
                );
            })
            .ok()
            .flatten()?;
        if reply.parent != posted.parent || reply.target_thread_id != posted.root_id().to_string() {
            return None;
        }
        session_targeted_by_reply(candidates, &reply).cloned()
    }

    /// The thread around the points where the candidate agents took part:
    /// their own messages, and the message being judged, each with
    /// [`WINDOW_RADIUS`] messages of surrounding conversation, and the name of
    /// whoever posted the message being judged.
    ///
    /// An unreadable thread yields an empty transcript rather than an error, so
    /// the judge still rules on the message itself instead of the whole path
    /// wedging on a thread read.
    async fn transcript(
        &self,
        posted: &MessagePostedMetadata,
        invocation: &AuthorizedInvocation,
        candidates: &[AgentSession],
    ) -> JudgedThread {
        let messages = match self.history.thread_messages(invocation).await {
            Ok(messages) => messages,
            Err(error) => {
                tracing::warn!(error = ?error, "thread read failed; judging without thread context");
                return JudgedThread {
                    transcript: String::new(),
                    author: UNNAMED_AUTHOR.to_owned(),
                };
            }
        };
        let author = messages
            .iter()
            .find(|message| message.id == posted.message_id)
            .and_then(|message| message.name.clone())
            .unwrap_or_else(|| UNNAMED_AUTHOR.to_owned());
        let agents: Vec<BotId> = candidates.iter().map(|session| session.bot_id).collect();
        let anchors: Vec<Uuid> = messages
            .iter()
            .filter(|message| {
                message.id == posted.message_id
                    || message
                        .sender
                        .as_bot()
                        .is_some_and(|bot| agents.contains(&bot.bot_id()))
            })
            .map(|message| message.id)
            .collect();

        JudgedThread {
            transcript: render_transcript(
                &thread_window(&messages, &anchors, WINDOW_RADIUS, TRANSCRIPT_CAP),
                &agents,
            ),
            author,
        }
    }

    /// The judge's probabilities, one per candidate; a failure or a malformed
    /// answer reads as addressed to nobody.
    async fn addressee_probabilities(
        &self,
        posted: &MessagePostedMetadata,
        transcript: &str,
        author: &str,
        agents: usize,
    ) -> Vec<f32> {
        match self
            .judge
            .addressee_probabilities(posted, transcript, author, agents)
            .await
        {
            Ok(probabilities) if probabilities.len() == agents => probabilities,
            Ok(probabilities) => {
                tracing::warn!(
                    expected = agents,
                    answered = probabilities.len(),
                    "implicit trigger judge answered for the wrong number of agents; treating as not addressed"
                );
                Vec::new()
            }
            Err(error) => {
                tracing::warn!(error = ?error, "implicit trigger judge failed; treating as not addressed");
                Vec::new()
            }
        }
    }
}

/// Which candidates the judge read a message as addressed to.
#[derive(Debug, PartialEq, Eq)]
enum Addressee {
    None,
    One(usize),
    Several,
}

impl Addressee {
    /// The outcome as recorded on the span and log.
    fn outcome(&self) -> &'static str {
        match self {
            Self::None => "not_addressed",
            Self::One(_) => "inferred",
            Self::Several => "ambiguous",
        }
    }
}

/// The transcript the judge reads, and who posted the message it judges.
struct JudgedThread {
    transcript: String,
    author: String,
}

/// Records one judgement on the `evaluate` span and as a log event: the
/// outcome, every probability in candidate order, the highest, the threshold,
/// and the agent it routed to. An empty probability list means the judge
/// failed or answered malformed, which reads as not addressed.
fn record_judgement(
    posted: &MessagePostedMetadata,
    probabilities: &[f32],
    addressee: &Addressee,
    agent_count: usize,
    routed_to: Option<BotId>,
) {
    let listed = probabilities
        .iter()
        .map(|probability| format!("{probability:.2}"))
        .collect::<Vec<_>>()
        .join(",");
    let top = probabilities
        .iter()
        .copied()
        .fold(None, |top: Option<f32>, probability| {
            Some(top.map_or(probability, |top| top.max(probability)))
        });

    let span = tracing::Span::current();
    span.record("agent.trigger.inferred.outcome", addressee.outcome());
    span.record("agent.trigger.inferred.agent_count", agent_count);
    span.record("agent.trigger.inferred.probabilities", listed.as_str());
    span.record("agent.trigger.inferred.threshold", ADDRESSED_THRESHOLD);
    if let Some(top) = top {
        span.record("agent.trigger.inferred.top_probability", top);
    }
    if let Some(bot_id) = routed_to {
        span.record(
            "agent.trigger.inferred.bot_id",
            tracing::field::display(bot_id),
        );
    }

    tracing::info!(
        message_id = %posted.message_id,
        outcome = addressee.outcome(),
        agent_count,
        probabilities = %listed,
        top_probability = ?top,
        threshold = ADDRESSED_THRESHOLD,
        bot_id = ?routed_to,
        "agent trigger judged an unmentioned message"
    );
}

/// A probability as the whole percentage an agent is told it was judged at.
fn confidence_percent(probability: f32) -> u8 {
    // The judge's probabilities are validated to 0..=1, so this stays in range;
    // the clamp keeps a malformed value from wrapping.
    (probability.clamp(0.0, 1.0) * 100.0).round() as u8
}

/// The single candidate whose probability reaches [`ADDRESSED_THRESHOLD`].
fn addressed_candidate(probabilities: &[f32]) -> Addressee {
    let mut addressed = probabilities
        .iter()
        .enumerate()
        .filter(|(_, probability)| **probability >= ADDRESSED_THRESHOLD)
        .map(|(index, _)| index);
    match (addressed.next(), addressed.next()) {
        (None, _) => Addressee::None,
        (Some(index), None) => Addressee::One(index),
        (Some(_), Some(_)) => Addressee::Several,
    }
}

fn log_no_event(
    posted: &MessagePostedMetadata,
    mentioned_bot: Option<BotId>,
    reason: NoEventReason,
) {
    tracing::debug!(
        message_id = %posted.message_id,
        ?mentioned_bot,
        ?reason,
        "agent trigger emitted no event"
    );
}

fn session_id(session: &ThreadSession) -> Option<AgentSessionId> {
    match session {
        ThreadSession::CreatedFromThread(session) => Some(session.id),
        ThreadSession::None => None,
    }
}

fn thread_event(
    session: AgentSession,
    kind: ThreadMessageKind,
    confidence: Option<u8>,
    posted: &MessagePostedMetadata,
) -> TriggerDecision {
    TriggerDecision::Existing {
        bot_id: session.bot_id,
        session_id: session.id,
        kind,
        confidence,
        message: posted.clone(),
    }
}

/// The live session the reply-target names: its bot as addressee, or uniquely
/// the message that opened the session.
fn session_targeted_by_reply<'a>(
    candidates: &'a [AgentSession],
    reply: &ExtractedExplicitReply,
) -> Option<&'a AgentSession> {
    if let Some(session) = session_named_by_bot(candidates, reply) {
        return Some(session);
    }
    session_named_by_originating_message(candidates, reply)
}

fn session_named_by_bot<'a>(
    candidates: &'a [AgentSession],
    reply: &ExtractedExplicitReply,
) -> Option<&'a AgentSession> {
    let sender = ChannelSender::parse_from_str(&reply.sender_id).ok()?;
    let bot_id = sender.as_bot()?.bot_id();
    candidates.iter().find(|session| session.bot_id == bot_id)
}

fn session_named_by_originating_message<'a>(
    candidates: &'a [AgentSession],
    reply: &ExtractedExplicitReply,
) -> Option<&'a AgentSession> {
    let target = Uuid::parse_str(&reply.target_message_id).ok()?;
    let mut matches = candidates
        .iter()
        .filter(|session| session.originating_message_id == Some(target));
    let session = matches.next()?;
    matches.next().is_none().then_some(session)
}
