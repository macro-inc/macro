//! What a session's system prompt says of things that change while it runs:
//! the owner's memory and the integrations they have connected.
//!
//! The system prompt comes before the whole conversation, so a prompt that
//! changes between turns makes the provider write the entire conversation to
//! its cache again. A session keeps the memory and integrations its first
//! turn saw for as long as that turn's request is in its history. A later
//! change reaches the model as an update on the request that first saw it,
//! repeated in place on every later turn, as `turn_docs` does for
//! documentation. A summary that replaces the first request, or a restart,
//! starts the prompt afresh.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Mutex, PoisonError};

use agent_session_core::model::AgentSessionId;
use tokio::time::Instant;

use crate::skill_routing::SESSION_IDLE;

#[cfg(test)]
mod test;

/// The parts of the system prompt that change while a session runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PromptFacts {
    /// The owner's memory block, if they have one.
    pub memory: Option<String>,
    /// The connected integrations reached through tool search, in the order
    /// the toolset names them.
    pub integrations: Vec<String>,
}

/// What a turn's system prompt carries, and the updates its requests carry.
#[derive(Debug, PartialEq, Eq)]
pub struct FrozenPrompt {
    /// What the system prompt says: what the session's first turn saw.
    pub facts: PromptFacts,
    /// Each request's update, by its place among the user messages, oldest
    /// first; appended to that request as `turn_docs::inject` appends
    /// documentation.
    pub updates: Vec<(usize, String)>,
}

/// The prompt facts each session froze. Kept in memory: after a restart the
/// next turn freezes what it sees.
#[derive(Default)]
pub struct SessionPrompts {
    sessions: Mutex<HashMap<AgentSessionId, Frozen>>,
}

struct Frozen {
    touched: Instant,
    /// The conversation generation at which the facts were frozen.
    generation: u64,
    /// The request the facts were frozen at, and a hash of its text.
    request: usize,
    text: u64,
    facts: PromptFacts,
    updates: Vec<Update>,
}

/// A change, told on the request that first saw it.
struct Update {
    request: usize,
    text: u64,
    /// The facts as of this update.
    facts: PromptFacts,
    /// The update as the model reads it, fixed once sent.
    rendered: String,
}

impl SessionPrompts {
    /// Drop the frozen prompt state for `session` (called on idle release or
    /// session teardown so a same-process reattach freezes afresh).
    pub fn release(&self, session: AgentSessionId) {
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&session);
    }

    /// Freeze `current` for the last of `requests` (the session's user
    /// messages, in order) under `generation`, and return what the turn's
    /// system prompt says and the updates its requests carry.
    ///
    /// A session's first turn freezes what it sees. Later turns keep it,
    /// and a change since the last one the model was told of becomes an
    /// update on the latest request. A request that runs again replaces its
    /// update. When `generation` advances (history cleared or compacted), or
    /// the request the facts were frozen at is no longer where it was, the
    /// turn freezes afresh. Forgets sessions idle for [`SESSION_IDLE`].
    pub fn freeze(
        &self,
        session: AgentSessionId,
        generation: u64,
        requests: &[String],
        current: PromptFacts,
    ) -> FrozenPrompt {
        let Some((request, request_text)) = requests.len().checked_sub(1).zip(requests.last())
        else {
            return FrozenPrompt {
                facts: current,
                updates: Vec::new(),
            };
        };
        let now = Instant::now();
        let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        sessions.retain(|_, frozen| now.duration_since(frozen.touched) < SESSION_IDLE);
        let still_there =
            |at: usize, text: u64| requests.get(at).map(|text| hash(text)) == Some(text);
        let frozen = sessions
            .entry(session)
            .and_modify(|frozen| {
                if frozen.generation != generation || !still_there(frozen.request, frozen.text) {
                    *frozen = Frozen::new(now, generation, request, request_text, current.clone());
                }
            })
            .or_insert_with(|| {
                Frozen::new(now, generation, request, request_text, current.clone())
            });
        frozen.touched = now;
        frozen
            .updates
            .retain(|update| update.request < request && still_there(update.request, update.text));
        let told = frozen
            .updates
            .last()
            .map_or(&frozen.facts, |update| &update.facts);
        if let Some(rendered) = render_update(told, &current) {
            frozen.updates.push(Update {
                request,
                text: hash(request_text),
                facts: current,
                rendered,
            });
        }
        FrozenPrompt {
            facts: frozen.facts.clone(),
            updates: frozen
                .updates
                .iter()
                .map(|update| (update.request, update.rendered.clone()))
                .collect(),
        }
    }
}

impl Frozen {
    fn new(now: Instant, generation: u64, request: usize, text: &str, facts: PromptFacts) -> Self {
        Self {
            touched: now,
            generation,
            request,
            text: hash(text),
            facts,
            updates: Vec::new(),
        }
    }
}

fn hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// What changed from `told` to `current`, as the model reads it; `None`
/// when nothing did.
fn render_update(told: &PromptFacts, current: &PromptFacts) -> Option<String> {
    let mut sections = Vec::new();
    if told.memory != current.memory {
        sections.push(match &current.memory {
            Some(memory) => format!(
                "The user's memory changed. It now reads as follows, in place of the \
                 <user_memory> in your instructions:\n<user_memory>\n{memory}\n</user_memory>"
            ),
            None => "The user's memory is now empty: disregard the <user_memory> in your \
                     instructions."
                .to_owned(),
        });
    }
    if told.integrations != current.integrations {
        sections.push(
            match agent_loop::render_connected_integrations(&current.integrations) {
                Some(section) => format!(
                    "The user's connected integrations changed. This replaces the list in \
                     your instructions:\n{section}"
                ),
                None => "The user has no integrations connected any more: disregard the \
                         list in your instructions."
                    .to_owned(),
            },
        );
    }
    (!sections.is_empty()).then(|| {
        format!(
            "<session_context_update>\n{}\n</session_context_update>",
            sections.join("\n\n")
        )
    })
}
