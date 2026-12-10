//! Each turn's code-mode kind, fixed the first time the turn asks for it.

use super::CodeModeKind;
use agent_session_core::model::AgentSessionId;
use std::collections::{HashMap, VecDeque};

/// Turns remembered at once; past it the oldest is forgotten, long after it
/// ended. Every turn is remembered, flag-off ones too, so this is sized for
/// all of a replica's turns over the longest a turn runs (about 40 bytes
/// each): a turn forgotten while it still runs would resolve its kind again.
const MAX_TURNS: usize = 65_536;

/// The kinds of recent turns, by session and turn, whichever way the flag
/// read. In memory: an in-process session's turn and its internal MCP calls
/// run in one process, and a sandboxed session's calls that reach another
/// replica read the flag there once for the turn, so only a flag flipped
/// between replicas' reads can make `ExecuteCode` refuse a call of the other
/// kind.
#[derive(Default)]
pub(super) struct TurnKinds {
    kinds: HashMap<(AgentSessionId, macro_uuid::Uuid), CodeModeKind>,
    order: VecDeque<(AgentSessionId, macro_uuid::Uuid)>,
}

impl TurnKinds {
    /// The kind remembered for `turn`.
    pub(super) fn get(
        &self,
        session: AgentSessionId,
        turn: macro_uuid::Uuid,
    ) -> Option<CodeModeKind> {
        self.kinds.get(&(session, turn)).copied()
    }

    /// Remember `kind` for `turn` unless another caller got there first;
    /// the kind the turn keeps.
    pub(super) fn settle(
        &mut self,
        session: AgentSessionId,
        turn: macro_uuid::Uuid,
        kind: CodeModeKind,
    ) -> CodeModeKind {
        if let Some(settled) = self.get(session, turn) {
            return settled;
        }
        if self.order.len() == MAX_TURNS
            && let Some(oldest) = self.order.pop_front()
        {
            self.kinds.remove(&oldest);
        }
        self.order.push_back((session, turn));
        self.kinds.insert((session, turn), kind);
        kind
    }
}

#[cfg(test)]
mod test;
