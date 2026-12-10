//! Where a turn's SDK documentation sits in its context: on the user message
//! that asked for it, not in the system prompt.
//!
//! Each turn picks different documentation. In the system prompt it came
//! before the history, so every new turn changed the prompt ahead of the
//! whole conversation and the provider's cache missed it. On its request's
//! message, a turn changes only what follows the previous one. A session
//! remembers what each request received so later turns repeat it in place,
//! byte for byte: editing an earlier request's documentation would change
//! the prompt ahead of everything after it, and the provider would write the
//! rest of the conversation to its cache again. Only a summary that replaces
//! a request forgets its documentation.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Mutex, PoisonError};

use agent_code_mode_core::SelectedDocumentation;
use agent_loop::types::{ChatMessage, ChatMessageContent, Role};
use agent_session_core::model::AgentSessionId;
use tokio::time::Instant;

use crate::skill_routing::SESSION_IDLE;

#[cfg(test)]
mod test;

/// The documentation each session's requests received. Kept in memory: after
/// a restart earlier requests go without theirs, and the next turn's
/// documentation still arrives.
#[derive(Default)]
pub struct SessionDocs {
    sessions: Mutex<HashMap<AgentSessionId, Received>>,
}

struct Received {
    touched: Instant,
    docs: Vec<Entry>,
}

/// One request's documentation, with the request it belongs to: its place
/// among the user messages and a hash of its text.
struct Entry {
    request: usize,
    text: u64,
    /// The parts this request carries, which later requests don't repeat.
    held: SelectedDocumentation,
    /// `held` as the model reads it, fixed once sent.
    docs: String,
}

impl SessionDocs {
    /// Record the ordinary documentation for replay, with an optional
    /// replacement used only for the current request and its tool rounds.
    pub fn add_with_turn_override(
        &self,
        session: AgentSessionId,
        requests: &[String],
        ordinary: SelectedDocumentation,
        turn_override: Option<SelectedDocumentation>,
    ) -> Vec<(usize, String)> {
        let mut received = self.add(session, requests, ordinary);
        if let (Some(override_docs), Some(request)) = (turn_override, requests.len().checked_sub(1))
        {
            received.retain(|(at, _)| *at != request);
            received.push((request, override_docs.render()));
        }
        received
    }

    /// Record that the last of `requests` (the session's user messages, in
    /// order) received the parts of `selected` no earlier request holds, and
    /// return each request's documentation, by request, oldest first.
    ///
    /// An entry whose request is no longer where it was (a summary replaced
    /// it, or the conversation was cleared) is forgotten, so what it held is
    /// sent again when a later request needs it. A request that runs again
    /// replaces what it received. Earlier requests' documentation never
    /// changes. Forgets sessions idle for [`SESSION_IDLE`].
    pub fn add(
        &self,
        session: AgentSessionId,
        requests: &[String],
        selected: SelectedDocumentation,
    ) -> Vec<(usize, String)> {
        let Some((request, request_text)) = requests.len().checked_sub(1).zip(requests.last())
        else {
            return Vec::new();
        };
        let now = Instant::now();
        let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        sessions.retain(|_, received| now.duration_since(received.touched) < SESSION_IDLE);
        let received = sessions.entry(session).or_insert_with(|| Received {
            touched: now,
            docs: Vec::new(),
        });
        received.touched = now;
        received.docs.retain(|entry| {
            entry.request < request
                && requests.get(entry.request).map(|text| hash(text)) == Some(entry.text)
        });

        let held = &received.docs;
        let fresh = SelectedDocumentation {
            catalog: selected.catalog.filter(|catalog| {
                !held
                    .iter()
                    .any(|entry| entry.held.catalog.as_ref() == Some(catalog))
            }),
            entities: selected
                .entities
                .into_iter()
                .filter(|entity| {
                    !held
                        .iter()
                        .any(|entry| entry.held.entities.contains(entity))
                })
                .collect(),
        };
        if !fresh.is_empty() {
            received.docs.push(Entry {
                request,
                text: hash(request_text),
                docs: fresh.render(),
                held: fresh,
            });
        }
        received
            .docs
            .iter()
            .map(|entry| (entry.request, entry.docs.clone()))
            .collect()
    }
}

fn hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// Append each request's documentation to its user message. Only the model's
/// copy of the context changes; the session log keeps what the user wrote.
pub fn inject(messages: &mut [ChatMessage], docs: &[(usize, String)]) {
    let requests = messages
        .iter_mut()
        .filter(|message| message.role == Role::User)
        .enumerate();
    for (request, message) in requests {
        let Some((_, text)) = docs.iter().find(|(at, _)| *at == request) else {
            continue;
        };
        if let ChatMessageContent::Text(content) = &mut message.content {
            content.push('\n');
            content.push_str(text);
        }
    }
}
