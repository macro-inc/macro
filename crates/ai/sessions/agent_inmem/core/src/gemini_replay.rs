//! Private Gemini replay state scoped to a single authorized in-memory
//! session. Every Gemini model replays through it, and it fails open: an
//! assistant turn without usable state replays unsigned.

use agent_client_protocol::schema::v1::RequestId;
use agent_loop::GeminiReplay;
use agent_session_core::model::AgentSessionId;
use model_owner::Owner;
use std::collections::HashMap;

use crate::session::{HistoryEntry, UserPrompt, assistant_message, messages_for_turn};
use agent_loop::types::{ChatMessage, Role};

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
    /// The state fell outside the session's replay budget.
    OverBudget,
    /// The turn's reply holds text Gemini did not write, such as the
    /// opener's line, so its state could never match it.
    Discarded,
}

/// A session's history as a Gemini turn replays it, and the turn's replay
/// state. The engine starts it once it knows which model serves the turn.
pub struct GeminiTurn {
    /// The conversation, with each turn that has valid state split into the
    /// provider's original rounds.
    pub messages: Vec<ChatMessage>,
    /// The turn's private replay state, seeded with earlier turns' state.
    pub replay: agent_loop::GeminiReplaySession,
    /// Earlier assistant turns, signed or not.
    assistant_turns: usize,
    /// Earlier turns without usable state, before the model is known.
    missing: usize,
    invalid: usize,
    compacted: usize,
    /// Why the most recent unsigned turn replays unsigned, before the model
    /// is known.
    recent: Option<ReplayFallback>,
    /// The model of the latest assistant turn's state, when it has some.
    latest_model: Option<String>,
}

impl GeminiTurn {
    /// Build from recorded history and the prompt being answered.
    #[must_use]
    pub fn new(history: &[HistoryEntry], prompt: &UserPrompt) -> Self {
        let mut turn = Self::empty();
        // One entry per prompt the request sends before this one.
        let mut offered: Vec<Option<GeminiReplay>> = Vec::new();
        let mut entries = history.iter().peekable();
        while let Some(entry) = entries.next() {
            match entry {
                HistoryEntry::User { prompt, .. } => {
                    turn.messages.push(prompt.to_chat_message());
                    offered.push(None);
                }
                HistoryEntry::Assistant(parts) => {
                    turn.assistant_turns += 1;
                    let saved = match entries.peek() {
                        Some(HistoryEntry::GeminiReplay(replay)) => {
                            entries.next();
                            Some(replay)
                        }
                        _ => None,
                    };
                    let rounds = saved.map(|replay| (replay, replay.assistant_rounds(parts)));
                    turn.latest_model = None;
                    match rounds {
                        Some((replay, Some(rounds))) => {
                            turn.messages
                                .extend(rounds.into_iter().map(assistant_message));
                            turn.latest_model = Some(replay.model().to_owned());
                            if let Some(slot) = offered.last_mut() {
                                *slot = Some(replay.clone());
                            }
                        }
                        Some((_, None)) => {
                            turn.messages.push(assistant_message(parts.clone()));
                            turn.invalid += 1;
                            turn.recent = Some(ReplayFallback::Invalid);
                        }
                        None => {
                            turn.messages.push(assistant_message(parts.clone()));
                            turn.missing += 1;
                            turn.recent = Some(ReplayFallback::Missing);
                        }
                    }
                }
                HistoryEntry::Summary(_) => {
                    turn.messages
                        .extend(messages_for_turn(std::slice::from_ref(entry), prompt));
                    // That call appends the prompt after the summary.
                    turn.messages.pop();
                    // The summary's preamble is a prompt of its own.
                    offered.push(None);
                    turn.compacted += 1;
                    turn.recent = Some(ReplayFallback::Compacted);
                    turn.latest_model = None;
                }
                // State without the assistant turn before it is never used,
                // and other models' rounds are not Gemini's to replay.
                HistoryEntry::GeminiReplay(_) | HistoryEntry::Rounds(_) => {}
            }
        }
        turn.messages.push(prompt.to_chat_message());
        turn.replay = agent_loop::GeminiReplaySession::new(offered);
        turn
    }

    /// The turn's messages, with each user message taken from `resolved`,
    /// the plain history after attachment resolution (inlined static-file
    /// images), and the assistant rounds from this replay history. Falls back
    /// to `resolved` when the two do not line up.
    #[must_use]
    pub fn take_messages(&mut self, resolved: Vec<ChatMessage>) -> Vec<ChatMessage> {
        let is_user = |message: &ChatMessage| message.role == Role::User;
        let users = resolved.iter().filter(|message| is_user(message)).count();
        if users
            != self
                .messages
                .iter()
                .filter(|message| is_user(message))
                .count()
        {
            return resolved;
        }
        let mut resolved_users = resolved.into_iter().filter(is_user);
        std::mem::take(&mut self.messages)
            .into_iter()
            .map(|message| {
                if is_user(&message) {
                    resolved_users.next().unwrap_or(message)
                } else {
                    message
                }
            })
            .collect()
    }

    /// A turn with no history to replay, such as a summary.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            messages: Vec::new(),
            replay: agent_loop::GeminiReplaySession::new(Vec::new()),
            assistant_turns: 0,
            missing: 0,
            invalid: 0,
            compacted: 0,
            recent: None,
            latest_model: None,
        }
    }

    /// Bind the turn to `model`, and log one warning when any earlier turn
    /// replays unsigned. Its reason is the most recent such turn's.
    pub fn start(&self, session: AgentSessionId, model: &str) -> Option<ReplayFallback> {
        let start = self.replay.start(model);
        let latest_other = self
            .latest_model
            .as_deref()
            .is_some_and(|saved| saved != model.trim());
        let reason = latest_other
            .then_some(ReplayFallback::OtherModel)
            .or(self.recent)
            .or((start.other_model_turns > 0).then_some(ReplayFallback::OtherModel))
            .or((start.over_budget_turns > 0).then_some(ReplayFallback::OverBudget))?;
        tracing::warn!(
            agent_session_id = %session,
            gemini.replay.fallback = <&'static str>::from(reason),
            gemini.replay.assistant_turns = self.assistant_turns,
            gemini.replay.signed_turns = start.signed_turns,
            gemini.replay.missing_turns = self.missing,
            gemini.replay.invalid_turns = self.invalid,
            gemini.replay.compacted = self.compacted,
            gemini.replay.other_model_turns = start.other_model_turns,
            gemini.replay.over_budget_turns = start.over_budget_turns,
            "Gemini history replays unsigned"
        );
        Some(reason)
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
