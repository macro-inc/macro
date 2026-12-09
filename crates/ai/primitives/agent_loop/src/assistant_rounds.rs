//! The model rounds one assistant turn took, and the provider reasoning each
//! carried, so a later turn replays the turn as the provider first read it.
//!
//! A provider caches a request as a prefix. Within a turn, each request holds
//! the turn's earlier rounds exactly as the model wrote them: one assistant
//! message per round, its reasoning items first (OpenAI's `rs_` items with
//! their `encrypted_content`, Anthropic's signed or redacted thinking). The
//! persisted parts keep neither the reasoning nor where one round ended and
//! the next began, so a replay that rebuilds the turn from them alone reads
//! differently from the request that cached it, and the provider writes the
//! rest of the conversation to its cache again on every turn.
//!
//! The reasoning is replayed only to the model that wrote it: another model
//! rejects a foreign signature or encrypted payload. Gemini keeps its own
//! replay ([`crate::GeminiReplay`]).

use rig_core::message::{Reasoning, ReasoningContent};

/// One model round the turn accepted: the reasoning it carried, in the order
/// the provider sent it. Reported as [`crate::StreamPart::ModelRound`] once
/// the round is accepted, after its text and before its tool calls.
#[derive(Clone, PartialEq)]
pub struct ModelRound {
    /// The routed model that wrote the round.
    pub model: String,
    /// The round's replayable reasoning items; may be empty.
    pub reasoning: Vec<Reasoning>,
}

impl std::fmt::Debug for ModelRound {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ModelRound")
            .field("model", &self.model)
            .field("reasoning_items", &self.reasoning.len())
            .finish()
    }
}

impl ModelRound {
    /// The round `content` describes, keeping only reasoning a provider
    /// accepts back: an encrypted or redacted payload, or signed text.
    /// Reasoning assembled from bare deltas carries neither and is left out,
    /// as rig leaves it out of the requests it sends.
    #[must_use]
    pub fn new(
        model: &str,
        content: &rig_core::OneOrMany<rig_core::message::AssistantContent>,
    ) -> Self {
        let reasoning = content
            .iter()
            .filter_map(|item| match item {
                rig_core::message::AssistantContent::Reasoning(reasoning)
                    if is_replayable(reasoning) =>
                {
                    Some(reasoning.clone())
                }
                _ => None,
            })
            .collect();
        Self {
            model: model.trim().to_owned(),
            reasoning,
        }
    }
}

fn is_replayable(reasoning: &Reasoning) -> bool {
    reasoning.content.iter().any(|content| {
        matches!(
            content,
            ReasoningContent::Encrypted(_)
                | ReasoningContent::Redacted { .. }
                | ReasoningContent::Text {
                    signature: Some(_),
                    ..
                }
        )
    })
}

/// One round of a recorded turn.
#[derive(Clone, PartialEq)]
pub(crate) struct Round {
    /// How many of the turn's tool calls came before this round's first.
    pub(crate) first_call: usize,
    pub(crate) reasoning: Vec<Reasoning>,
}

/// The rounds of one finished assistant turn, by the model that wrote them.
#[derive(Clone, PartialEq)]
pub struct AssistantRounds {
    model: String,
    rounds: Vec<Round>,
}

impl std::fmt::Debug for AssistantRounds {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AssistantRounds")
            .field("model", &self.model)
            .field("rounds", &self.rounds.len())
            .finish_non_exhaustive()
    }
}

impl AssistantRounds {
    pub(crate) fn new(model: String) -> Self {
        Self {
            model,
            rounds: Vec::new(),
        }
    }

    pub(crate) fn push(&mut self, first_call: usize, reasoning: Vec<Reasoning>) {
        self.rounds.push(Round {
            first_call,
            reasoning,
        });
    }

    /// The model that wrote the turn.
    #[must_use]
    pub fn model(&self) -> &str {
        &self.model
    }

    /// Whether `model` may read this turn's reasoning back.
    #[must_use]
    pub fn is_for_model(&self, model: &str) -> bool {
        self.model == model.trim()
    }

    /// Byte size of opaque provider reasoning payloads carried by these rounds
    /// (encrypted blobs, redacted blocks, and thinking signatures), excluding
    /// visible thinking and summary text already counted in assistant parts.
    #[must_use]
    pub fn opaque_reasoning_bytes(&self) -> usize {
        self.rounds
            .iter()
            .flat_map(|round| round.reasoning.iter())
            .flat_map(|reasoning| reasoning.content.iter())
            .map(|content| match content {
                ReasoningContent::Encrypted(data) | ReasoningContent::Redacted { data } => {
                    data.len()
                }
                ReasoningContent::Text {
                    signature: Some(signature),
                    ..
                } => signature.len(),
                _ => 0,
            })
            .sum()
    }

    pub(crate) fn rounds(&self) -> &[Round] {
        &self.rounds
    }
}
