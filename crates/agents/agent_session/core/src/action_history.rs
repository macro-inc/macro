//! Recover action facts independently of the currently displayed replay history.

use agent_fold_core::lifecycle::LifecycleFold;
use agent_fold_core::model::{StopReason, TurnId, TurnSignal};
use agent_runtime_protocol_core::action::AgentActionId;
use agent_runtime_protocol_core::notification::{Notification, input_from_runtime};
use agent_runtime_protocol_core::schema::v0::{
    AcpMessage, SystemEvent, ToRuntimeMessage, ToServerMessage,
};

use super::model::{AgentSessionLog, Message, StoredAgentSessionLog};

/// Durable evidence that an action reached its session, and how it ended.
#[derive(Debug, PartialEq)]
pub enum RecordedAction {
    /// A prompt was recorded, without a terminal response or disconnect yet.
    Running {
        /// The turn started by the recorded prompt.
        turn: TurnId,
        /// Original authenticated sender; absent on a system event.
        actor: Option<macro_user_id::user_id::MacroUserIdStr<'static>>,
    },
    /// The original ACP response, even if a later load replaced its transcript.
    Finished {
        /// A validated system-only noop, with no assistant message.
        notification_noop: bool,
        /// The turn whose terminal response was recorded.
        turn: TurnId,
        /// Why the turn ended, as reported by the lifecycle fold.
        stop: StopReason,
        /// The final assistant text captured for that turn, if any.
        last_text: Option<String>,
    },
    /// A disconnect was recorded after the prompt and before any response.
    Interrupted {
        /// The turn interrupted by the disconnect.
        turn: TurnId,
    },
}

pub(super) fn recorded_action(
    entries: Vec<StoredAgentSessionLog>,
    action: AgentActionId,
) -> Option<RecordedAction> {
    let mut fold = LifecycleFold::new();
    let mut prompt = None;
    let mut disconnected = false;
    let mut actor = None;
    for stored in entries {
        let mut entry = stored.entry;
        entry.logged_at = Some(stored.created_at);
        disconnected |= prompt.is_some()
            && matches!(
                entry.content,
                Message::ToServer(ToServerMessage::Event {
                    event: SystemEvent::Disconnected
                })
            );
        if is_prompt(&entry, action) {
            prompt = Some(fold.inner().turn_for_prompt(action));
            actor = entry.user_id.clone();
            // A prompt sent again after a disconnect is running again: only
            // a disconnect after the latest send interrupts it.
            disconnected = false;
        }
        let answers_action = matches!(&entry.content,
            Message::ToServer(ToServerMessage::Acp(AcpMessage(frame)))
            if frame.response_id().and_then(AgentActionId::from_request_id) == Some(action));
        let pushed = fold.push(entry);
        for signal in pushed.signals {
            if let TurnSignal::TurnEnded {
                turn,
                action_id,
                stop,
                last_text,
                notification_noop,
            } = signal
                && (action_id == Some(action) || (action_id.is_none() && answers_action))
            {
                // A completed turn wins over any later disconnect or replay.
                return Some(RecordedAction::Finished {
                    notification_noop,
                    turn,
                    stop,
                    last_text,
                });
            }
        }
    }
    prompt.map(|turn| {
        if disconnected {
            RecordedAction::Interrupted { turn }
        } else {
            RecordedAction::Running { turn, actor }
        }
    })
}

/// One turn a session's durable log recorded, as [`recorded_turns`] reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedTurn {
    /// The action whose prompt opened the turn.
    pub action: AgentActionId,
    /// Who the prompt was logged for; absent on a bot's prompt or a system
    /// event.
    pub actor: Option<macro_user_id::user_id::MacroUserIdStr<'static>>,
    /// A system turn: a wake made of events alone, which nobody typed.
    pub system: bool,
    /// The events the harness attached to the prompt (all of a system
    /// turn's input); empty when it carried none.
    pub notifications: Vec<Notification>,
    /// The reply's last prose, once the turn has finished with one.
    pub last_text: Option<String>,
}

/// The turns of the log up to and including `action`'s, oldest first. A
/// prompt sent again after a disconnect is one turn; empty when `action`
/// was never prompted.
pub(super) fn recorded_turns(
    entries: Vec<StoredAgentSessionLog>,
    action: AgentActionId,
) -> Vec<RecordedTurn> {
    let mut fold = LifecycleFold::new();
    let mut turns: Vec<RecordedTurn> = Vec::new();
    for stored in entries {
        let mut entry = stored.entry;
        entry.logged_at = Some(stored.created_at);
        if let Some(prompted) = prompted_action(&entry) {
            let turn = RecordedTurn {
                action: prompted,
                actor: entry.user_id.clone(),
                system: matches!(entry.content, Message::Notification(_)),
                notifications: attached_notifications(&entry),
                last_text: None,
            };
            match turns.iter_mut().find(|turn| turn.action == prompted) {
                Some(resent) => *resent = turn,
                None => turns.push(turn),
            }
        }
        let answered = match &entry.content {
            Message::ToServer(ToServerMessage::Acp(AcpMessage(frame))) => {
                frame.response_id().and_then(AgentActionId::from_request_id)
            }
            _ => None,
        };
        for signal in fold.push(entry).signals {
            if let TurnSignal::TurnEnded {
                action_id,
                last_text,
                ..
            } = signal
                && let Some(ended) = action_id.or(answered)
                && let Some(turn) = turns.iter_mut().find(|turn| turn.action == ended)
            {
                turn.last_text = last_text;
            }
        }
    }
    match turns.iter().position(|turn| turn.action == action) {
        Some(last) => {
            turns.truncate(last + 1);
            turns
        }
        None => Vec::new(),
    }
}

/// The action a durable outgoing prompt carries, even if it renders no text.
fn prompted_action(entry: &AgentSessionLog) -> Option<AgentActionId> {
    match &entry.content {
        Message::ToRuntime(ToRuntimeMessage::Acp(AcpMessage(
            agent_client_protocol::RawJsonRpcMessage::Request(request),
        )))
        | Message::Notification(ToRuntimeMessage::Acp(AcpMessage(
            agent_client_protocol::RawJsonRpcMessage::Request(request),
        ))) if request.method.as_ref() == "session/prompt" => {
            AgentActionId::from_request_id(&request.id)
        }
        _ => None,
    }
}

/// The events the harness attached to a durable outgoing prompt.
fn attached_notifications(entry: &AgentSessionLog) -> Vec<Notification> {
    match &entry.content {
        Message::ToRuntime(message) | Message::Notification(message) => input_from_runtime(message)
            .map(|input| input.notifications)
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Whether a durable outgoing prompt carries the action, even if it renders no text.
pub(crate) fn is_prompt(entry: &AgentSessionLog, action: AgentActionId) -> bool {
    prompted_action(entry) == Some(action)
}

#[cfg(test)]
mod test;
