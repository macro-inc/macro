//! Which agent turns are running, read off the ACP wire.
//!
//! A turn is a `session/prompt` request the agent has not answered yet. The
//! self-updater restarts macrod only while none is outstanding.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};

use agent_client_protocol::schema::v1::RequestId;

use crate::acp_line::{FromAgent, Line, ToAgent};

#[cfg(test)]
mod test;

/// The ids of prompt requests sent to the ACP agent and not yet answered.
#[derive(Clone, Default)]
pub struct ActiveTurns {
    prompt_ids: Arc<Mutex<HashSet<RequestId>>>,
}

impl ActiveTurns {
    /// Record a line crossing the agent's stdio: a prompt request starts a
    /// turn, the response with the same id ends it.
    pub(crate) fn observe(&self, line: &Line) {
        let mut prompt_ids = self
            .prompt_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match line {
            Line::ToAgent(ToAgent::Prompt { id, .. }) => {
                prompt_ids.insert(id.clone());
            }
            Line::FromAgent(FromAgent::Answer { id, .. }) => {
                prompt_ids.remove(id);
            }
            _ => {}
        }
    }

    /// The agent process ended: none of its turns can still be running.
    pub fn clear(&self) {
        self.prompt_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// The prompt ids still running, to hand to the next process image,
    /// each as its JSON text (`7`, `"a"`).
    pub fn snapshot(&self) -> Vec<String> {
        self.prompt_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|id| serde_json::to_string(id).expect("a request id is JSON"))
            .collect()
    }

    /// Continue tracking turns an earlier process image saw start. An id
    /// that is not a JSON-RPC id cannot match any answer, so it is dropped.
    pub fn restore(&self, prompt_ids: impl IntoIterator<Item = String>) {
        let ids = prompt_ids.into_iter().filter_map(|id| {
            serde_json::from_str(&id)
                .inspect_err(|_| tracing::warn!("dropping a handed-over turn id that is not JSON"))
                .ok()
        });
        self.prompt_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(ids);
    }

    /// Whether no turn is running.
    pub fn is_idle(&self) -> bool {
        self.active_count() == 0
    }

    pub fn active_count(&self) -> usize {
        self.prompt_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}
