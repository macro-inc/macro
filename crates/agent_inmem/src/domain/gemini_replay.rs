//! Private Gemini replay state scoped to a single authorized in-memory
//! session. Every Gemini model replays through it, and it fails open: an
//! assistant turn without usable state replays unsigned.

use agent::GeminiReplay;
use agent_client_protocol::schema::v1::RequestId;
use agent_session::domain::model::AgentSessionId;
use model_owner::Owner;
use std::collections::HashMap;

use crate::domain::session::{HistoryEntry, UserPrompt, assistant_message, messages_for_turn};
use agent::types::ChatMessage;

/// The session runtime's private replay store. ACP consumers never read it.
// Object-safe: the manager holds it as `Arc<dyn GeminiReplayStore>`.
#[async_trait::async_trait]
pub trait GeminiReplayStore: Send + Sync + 'static {
    /// Save the replay for a completed turn, and prune expired state.
    async fn save(
        &self,
        session: AgentSessionId,
        owner: &Owner,
        request: &RequestId,
        replay: &GeminiReplay,
    ) -> anyhow::Result<()>;

    /// Load unexpired state for the session's known, unambiguous prompt IDs.
    async fn load(
        &self,
        session: AgentSessionId,
        owner: &Owner,
        requests: &[RequestId],
    ) -> anyhow::Result<HashMap<RequestId, GeminiReplay>>;
}

/// Why a Gemini turn replays some history unsigned.
#[derive(Clone, Copy, Debug, Eq, PartialEq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum ReplayFallback {
    /// The turn has no saved state: it predates replay, or its state
    /// expired.
    Missing,
    /// The saved state does not match the turn's recorded parts.
    Invalid,
    /// A summary replaced the turns before it.
    Compacted,
    /// The state belongs to another Gemini model.
    OtherModel,
    /// The turn's responses could not be recorded, so it saved none.
    CaptureFailed,
    /// The turn's state could not be saved.
    SaveFailed,
}

/// How the latest assistant turn stands for replay.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LatestTurn {
    /// No assistant turn yet.
    Empty,
    /// It has valid state from this model.
    Saved(String),
    /// It replays unsigned.
    Unsigned(ReplayFallback),
}

/// A session's history as a Gemini turn replays it, and the turn's replay
/// state. The engine starts it once it knows which model serves the turn.
pub struct GeminiTurn {
    /// The conversation, with each turn that has valid state split into the
    /// provider's original rounds.
    pub messages: Vec<ChatMessage>,
    /// The turn's private replay state, seeded with earlier turns' state.
    pub replay: agent::GeminiReplaySession,
    /// Earlier assistant turns, signed or not.
    assistant_turns: usize,
    /// How the turn nearest the prompt replays.
    latest: LatestTurn,
}

impl GeminiTurn {
    /// Build from recorded history and the prompt being answered.
    #[must_use]
    pub fn new(history: &[HistoryEntry], prompt: &UserPrompt) -> Self {
        let mut messages = Vec::new();
        let mut replays = Vec::new();
        let mut assistant_turns = 0;
        let mut latest = LatestTurn::Empty;
        let mut entries = history.iter().peekable();
        while let Some(entry) = entries.next() {
            match entry {
                HistoryEntry::User { prompt, .. } => messages.push(prompt.to_chat_message()),
                HistoryEntry::Assistant(parts) => {
                    assistant_turns += 1;
                    let saved = match entries.peek() {
                        Some(HistoryEntry::GeminiReplay(replay)) => {
                            entries.next();
                            Some(replay)
                        }
                        _ => None,
                    };
                    let rounds = saved.map(|replay| (replay, replay.assistant_rounds(parts)));
                    match rounds {
                        Some((replay, Some(rounds))) => {
                            messages.extend(rounds.into_iter().map(assistant_message));
                            replays.push(replay.clone());
                            latest = LatestTurn::Saved(replay.model().to_owned());
                        }
                        Some((_, None)) => {
                            messages.push(assistant_message(parts.clone()));
                            latest = LatestTurn::Unsigned(ReplayFallback::Invalid);
                        }
                        None => {
                            messages.push(assistant_message(parts.clone()));
                            latest = LatestTurn::Unsigned(ReplayFallback::Missing);
                        }
                    }
                }
                HistoryEntry::Summary(_) => {
                    messages.extend(messages_for_turn(std::slice::from_ref(entry), prompt));
                    // That call appends the prompt after the summary.
                    messages.pop();
                    latest = LatestTurn::Unsigned(ReplayFallback::Compacted);
                }
                // State without the assistant turn before it is never used.
                HistoryEntry::GeminiReplay(_) => {}
            }
        }
        messages.push(prompt.to_chat_message());
        Self {
            messages,
            replay: agent::GeminiReplaySession::new(replays),
            assistant_turns,
            latest,
        }
    }

    /// A turn with no history to replay, such as a summary.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            messages: Vec::new(),
            replay: agent::GeminiReplaySession::new(Vec::new()),
            assistant_turns: 0,
            latest: LatestTurn::Empty,
        }
    }

    /// Bind the turn to `model`. When the turn nearest the prompt replays
    /// unsigned, log why once: later turns carry their own state again.
    pub fn start(&self, session: AgentSessionId, model: &str) {
        let start = self.replay.start(model);
        let fallback = match &self.latest {
            LatestTurn::Empty => None,
            LatestTurn::Saved(saved) if saved == model.trim() => None,
            LatestTurn::Saved(_) => Some(ReplayFallback::OtherModel),
            LatestTurn::Unsigned(reason) => Some(*reason),
        };
        let Some(reason) = fallback else {
            return;
        };
        macro_rules! fallback {
            ($level:ident) => {
                tracing::$level!(
                    agent_session_id = %session,
                    gemini.replay.fallback = <&'static str>::from(reason),
                    gemini.replay.signed_turns = start.signed_turns,
                    gemini.replay.other_model_turns = start.other_model_turns,
                    gemini.replay.over_budget_turns = start.over_budget_turns,
                    gemini.replay.assistant_turns = self.assistant_turns,
                    "Gemini history replays unsigned"
                )
            };
        }
        // Missing state is the steady state for turns from before replay,
        // past its retention, or opened by another model's line.
        if reason == ReplayFallback::Missing {
            fallback!(debug);
        } else {
            fallback!(warn);
        }
    }
}

/// Log a turn that saves no replay state, so the next turn replays it
/// unsigned. Opaque IDs only.
pub fn warn_unsaved(session: AgentSessionId, reason: ReplayFallback) {
    tracing::warn!(
        agent_session_id = %session,
        gemini.replay.fallback = <&'static str>::from(reason),
        "Gemini turn saved no replay state"
    );
}

#[cfg(test)]
mod test;
