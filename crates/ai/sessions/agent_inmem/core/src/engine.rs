//! The seam between the ACP surface and the agentic loop that serves it.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use agent_api_keys_core::TurnFunding;
use agent_loop::ReasoningEffort;
use agent_loop::types::ChatMessage;
use agent_loop::{AgentError, StreamPart};
use agent_runtime_protocol_core::action::AgentActionId;
use agent_tools::user_tool_review::UserToolReviewer;
use bot_id::BotId;
use mcp_toolset::RemoteMcpToolSet;
use model_owner::Owner;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::user_input::SharedUserInputRequester;

/// Who the agent is: the bot a session belongs to, by id and by name.
///
/// The name and handle go into the turn's system prompt so the model knows
/// who it is; the id and name also make the turn's tools act as that bot, so
/// what the agent writes is attributed to it - and presented under its name
/// wherever a reader sees the write happen, such as the cursor the editing
/// worker draws - rather than to Macro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentIdentity {
    /// The bot the session belongs to.
    pub bot: BotId,
    /// Display name, e.g. `Grunk`.
    pub name: String,
    /// Stable `@` handle without a leading `@`, e.g. `grunk`.
    pub handle: String,
}

/// Everything one conversational turn needs.
pub struct TurnRequest {
    /// The history as a Gemini model replays it, when the turn may run on
    /// one. The engine uses it in place of `messages` once it has chosen a
    /// Gemini model.
    pub gemini: Option<crate::gemini_replay::GeminiTurn>,
    /// Earlier turns' model rounds, by the index of their message in
    /// `messages`, for the engine to replay to the model that wrote them
    /// (see [`agent_loop::to_rig_messages_replaying`]).
    pub rounds: Vec<(usize, agent_loop::AssistantRounds)>,
    /// Current conversation prefix generation (bumped on history clear and
    /// compaction), so frozen prompt state resets across prefix resets even
    /// when a restarted conversation opens with identical text.
    pub history_generation: u64,
    /// Action identifier from the ACP request envelope, when available.
    pub action_id: Option<AgentActionId>,
    /// Whether the turn answers the user, runs as a subagent, or condenses the conversation.
    pub purpose: TurnPurpose,
    /// How the session's reader receives the reply.
    pub delivery: ReplyDelivery,
    /// The session the turn belongs to.
    pub session_id: agent_session_core::model::AgentSessionId,
    /// Counts what the turn is waiting on a person for - a question, or a
    /// tool call held for the owner - so the idle timeout leaves it be.
    pub awaiting: Arc<AwaitingUser>,
    /// The session's owner, whom the turn acts on behalf of: tools run with
    /// their identity and token usage is recorded against them. Both need a
    /// person, which the engine asks of this rather than assumes.
    pub owner: Owner,
    /// What the turn's model calls, and its tools', are metered as: the
    /// session's feature.
    pub feature: ai_usage_core::AiFeature,
    /// Model id the turn runs on. Unknown ids fall back to the loop's
    /// default model rather than failing the turn.
    pub model: String,
    /// Provider-independent effort selected for this session.
    pub reasoning_effort: ReasoningEffort,
    /// Inference speed applied without changing model or reasoning effort.
    pub speed: agent_loop::ModelSpeed,
    /// Who this agent is. Folded into every turn's system prompt so the
    /// model can answer "who are you" even when the session has no
    /// instructions. `None` leaves the standing prompt unnamed.
    pub identity: Option<AgentIdentity>,
    /// The session's instructions, appended to the engine's own system
    /// prompt. `None` runs the engine's default prompt unchanged. For a
    /// [`TurnPurpose::Summary`] call, the whole system prompt.
    pub instructions: Option<String>,
    /// The full conversation, oldest first, ending with the prompt being
    /// answered.
    pub messages: Vec<ChatMessage>,
    /// Tools of the MCP servers the session was handed, composed next to the
    /// native Macro tools. `None` when the session has none.
    pub mcp_tools: Option<RemoteMcpToolSet>,
    /// Cancelling this token stops the turn; the stream ends after the
    /// engine has drained cooperatively.
    pub cancel: CancellationToken,
    /// User-input capability for model-callable tools. Absent when the ACP
    /// client did not advertise form elicitation.
    pub user_input: Option<SharedUserInputRequester>,
    /// Puts a user tool's call (`SendEmail`, `CreateCalendarEvent`) to the
    /// user for review mid-turn, so the tool is finished - run as edited, or
    /// rejected - before the model reads its result. Absent for the same
    /// reason as `user_input`; a pending call then stays pending.
    pub reviewer: Option<Arc<dyn UserToolReviewer>>,
    /// What the turn's model calls run on: the agent's own key, with their
    /// usage recorded against it rather than the owner's allowance, or Macro
    /// usage already admitted. Only `SessionFunding` makes one, so no turn
    /// runs unadmitted or charges the allowance of an agent on its key.
    pub funding: TurnFunding,
    /// The turn's code-mode kind, read once when it started: the system
    /// prompt and the code-mode tools it offers follow it.
    pub code_mode_kind: agent_code_mode_core::CodeModeKind,
}

/// What part a session's agent plays among subagents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnRole {
    /// It calls its tools itself.
    Agent,
    /// It only delegates: its tools are `Delegate`, `StopRun`, `MessageRun`,
    /// `SearchRuns`, and `ReadRun`, and every other tool call happens in a
    /// subagent run.
    Delegating,
    /// It is a subagent run, working one delegated task with the full toolset
    /// and no human to ask.
    Subagent,
}

impl TurnRole {
    /// Derive the turn's role from its purpose and resolved experiments.
    /// Child subagent turns and summaries never delegate, even if
    /// `experiments.subagent_orchestrator` is set.
    #[must_use]
    pub const fn resolve(
        purpose: TurnPurpose,
        experiments: crate::experiments::AgentExperiments,
    ) -> Self {
        match purpose {
            TurnPurpose::Subagent => Self::Subagent,
            TurnPurpose::Conversation if experiments.subagent_orchestrator => Self::Delegating,
            TurnPurpose::Conversation | TurnPurpose::Summary => Self::Agent,
        }
    }
}

/// Whether a model call answers the user, works a delegated subagent task, or
/// condenses the conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnPurpose {
    /// A turn of the conversation, with the agent's tools (or subagent tools
    /// when `experiments.subagent_orchestrator` is enabled).
    Conversation,
    /// A child subagent turn, with the full workspace toolset and no human
    /// elicitation or further delegation.
    Subagent,
    /// A call that condenses the conversation for its continuation - its
    /// summary, or an image read for it. No tools, no memory, no opening
    /// line, and `instructions` as its whole system prompt.
    Summary,
}

impl TurnPurpose {
    /// Whether this turn answers a prompt with tools (top-level or subagent),
    /// as opposed to summarizing history.
    #[must_use]
    pub const fn is_conversation(self) -> bool {
        matches!(self, Self::Conversation | Self::Subagent)
    }
}

/// How the session's reader receives a reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyDelivery {
    /// Live, as the model writes it, so a fast model's opening line shows
    /// long before the turn's own first token.
    Streamed,
    /// Only once the turn has finished, as one message (a reply posted to the
    /// thread of the message that mentioned the agent). An opening line would
    /// arrive with the rest, so none is written.
    Whole,
    /// Never: the session runs out of sight (a routine draft), and only what
    /// its tools do counts. Its turns go without an opening line, skills,
    /// conversational guidance and every tool but code mode's, so each model
    /// call reads a fraction of a conversation's prompt.
    Unseen,
}

/// How many things a turn currently waits on a person for. Shared between
/// whatever is waiting (a question to the user, a tool call held for the
/// owner), which counts itself in, and the turn loop, which reads it to tell
/// "waiting on someone" from "hung".
#[derive(Debug, Default)]
pub struct AwaitingUser(AtomicUsize);

impl AwaitingUser {
    /// Whether anything is being waited on.
    #[must_use]
    pub fn is_waiting(&self) -> bool {
        self.0.load(Ordering::Acquire) > 0
    }

    /// Count one wait until the guard drops - on an answer, an error, or the
    /// waiting future being cancelled.
    pub fn begin(&self) -> AwaitingGuard<'_> {
        self.0.fetch_add(1, Ordering::AcqRel);
        AwaitingGuard(self)
    }
}

/// One wait, counted until dropped.
pub struct AwaitingGuard<'a>(&'a AwaitingUser);

impl Drop for AwaitingGuard<'_> {
    fn drop(&mut self) {
        self.0.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Runs one conversational turn and streams its parts back.
///
/// The trait is the testing seam: the ACP surface is exercised against a
/// scripted engine, and production plugs in
/// `agent_inmem::rig_engine::RigTurnEngine`.
pub trait TurnEngine: Send + Sync + 'static {
    /// Model ids this engine deployment can run and therefore advertises over
    /// ACP. The order is the picker order.
    fn supported_models(&self) -> &[&str];

    /// Start the turn. Parts arrive on the returned receiver; the stream
    /// ending is the turn ending, and an `Err` item is a turn-fatal failure.
    fn run_turn(&self, request: TurnRequest) -> mpsc::Receiver<Result<StreamPart, AgentError>>;

    /// Drop any in-memory per-session state held by the engine (such as frozen
    /// prompt facts) when the session is torn down on idle release or delete.
    fn release_session(&self, _session_id: agent_session_core::model::AgentSessionId) {}
}
