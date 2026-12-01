//! Derive action completion from effective history, not connection state.

use agent_fold::domain::harness::macro_tools::{is_tool_lookup, mcp_tool};
use agent_fold::domain::lifecycle::LifecycleFold;
use agent_fold::domain::model::{
    Author, FoldedMessage, MessagePart, PendingInteraction, StopReason, ToolDetail, ToolName,
    ToolStatus, TurnSignal,
};
use agent_runtime_protocol::domain::action::AgentActionId;
use agent_runtime_protocol::domain::schema::v0::SystemEvent;

use super::models::{
    RoutineActionStatus, RoutineAgentSummary, RoutineFailureReason, RoutinePendingReason,
    RoutineStatusSnapshot,
};
use crate::domain::model::{SessionStatus, StoredAgentSessionLog};

#[cfg(test)]
fn action_status(
    entries: Vec<StoredAgentSessionLog>,
    action_id: AgentActionId,
    session_status: &SessionStatus,
) -> RoutineActionStatus {
    action_snapshot(entries, action_id, session_status, false, |_| None).status
}

pub(super) fn action_snapshot(
    entries: Vec<StoredAgentSessionLog>,
    action_id: AgentActionId,
    session_status: &SessionStatus,
    include_summary: bool,
    sdk_operation_writes: fn(&str) -> Option<bool>,
) -> RoutineStatusSnapshot {
    let mut fold = LifecycleFold::new();
    let mut terminal = None;
    for row in entries {
        for signal in fold.push(row.entry).signals {
            if let TurnSignal::TurnEnded {
                action_id: Some(ended),
                stop,
                ..
            } = signal
                && ended == action_id
            {
                terminal = Some(classify_stop(&stop));
            }
        }
    }
    let messages = fold.inner().messages();
    let mut prompts = messages
        .iter()
        .filter(|message| matches!(message.author, Author::User { .. }));
    let initial_prompt = prompts
        .next()
        .filter(|message| message.request_id == Some(action_id));
    let prompt =
        initial_prompt.or_else(|| prompts.find(|message| message.request_id == Some(action_id)));
    let response = prompt.and_then(|prompt| {
        messages
            .iter()
            .find(|message| message.id == prompt.id && matches!(message.author, Author::Agent))
    });
    // A successful session/load replaces messages without emitting historical
    // TurnEnded signals. Its committed transcript remains authoritative.
    if let Some(status) = terminal.or_else(|| response?.stop.as_ref().map(classify_stop)) {
        return RoutineStatusSnapshot {
            status,
            summary: response
                .filter(|_| include_summary && initial_prompt.is_some())
                .map(|message| summarize(message, sdk_operation_writes)),
        };
    }

    if let Some(prompt) = prompt {
        for pending in &fold.inner().metadata().pending_interactions {
            if pending.turn() == prompt.id.0 {
                let reason = match pending {
                    // A held tool call waits on the owner's say-so, which a
                    // routine can no more give than a permission.
                    PendingInteraction::Permission(_) | PendingInteraction::ToolApproval(_) => {
                        RoutinePendingReason::Permission
                    }
                    PendingInteraction::Elicitation(_) => RoutinePendingReason::Elicitation,
                };
                return pending_status(reason);
            }
        }
    }
    let reason = if matches!(
        session_status,
        SessionStatus::Disconnected | SessionStatus::Event(SystemEvent::Disconnected)
    ) || fold.inner().metadata().status.as_deref() == Some("disconnected")
    {
        RoutinePendingReason::Disconnected
    } else if prompt.is_some() {
        RoutinePendingReason::Running
    } else {
        RoutinePendingReason::AwaitingPrompt
    };
    pending_status(reason)
}

fn pending_status(reason: RoutinePendingReason) -> RoutineStatusSnapshot {
    RoutineStatusSnapshot {
        status: RoutineActionStatus::Pending(reason),
        summary: None,
    }
}

fn summarize(
    message: &FoldedMessage,
    sdk_operation_writes: fn(&str) -> Option<bool>,
) -> RoutineAgentSummary {
    let mut has_reply = false;
    let mut tool_calls = 0u32;
    let mut changes = Some(0u32);
    for part in message.parts.iter() {
        match part {
            MessagePart::ToolUse {
                name,
                status,
                detail,
                ..
            } => {
                has_reply = false;
                tool_calls = tool_calls.saturating_add(1);
                changes = changes.and_then(|count| {
                    call_changed(name, *status, detail, sdk_operation_writes)
                        .map(|changed| count.saturating_add(u32::from(changed)))
                });
            }
            MessagePart::Text { .. } => has_reply = true,
            _ => {}
        }
    }
    // Pre-tool text is progress. Use the fold's terminal prose, without
    // NULs, which PostgreSQL cannot store in JSONB.
    let reply = has_reply
        .then(|| message.last_text())
        .flatten()
        .map(|text| {
            text.chars()
                .filter(|&c| c != '\0')
                .take(400)
                .collect::<String>()
        })
        .filter(|text| !text.trim().is_empty());
    RoutineAgentSummary {
        reply,
        tool_calls,
        changes,
    }
}

fn call_changed(
    name: &ToolName,
    status: ToolStatus,
    detail: &ToolDetail,
    sdk_operation_writes: fn(&str) -> Option<bool>,
) -> Option<bool> {
    if is_tool_lookup(name) {
        return Some(false);
    }
    if mcp_tool(name) == Some("ExecuteCode") {
        // A program may write successfully before a later operation fails.
        // The receipt lists the observed inner calls even on program failure.
        return code_changed(detail, sdk_operation_writes);
    }
    match (status, detail) {
        (
            ToolStatus::Completed,
            ToolDetail::Edit { .. } | ToolDetail::Delete { .. } | ToolDetail::Move { .. },
        ) => Some(true),
        (
            ToolStatus::Completed,
            ToolDetail::Read { .. }
            | ToolDetail::Search { .. }
            | ToolDetail::Fetch { .. }
            | ToolDetail::Think { .. }
            | ToolDetail::View { .. },
        ) => Some(false),
        (ToolStatus::Completed, _) => None,
        (ToolStatus::Failed | ToolStatus::Pending, _) => Some(false),
        (ToolStatus::Running, _) => None,
    }
}

fn code_changed(
    detail: &ToolDetail,
    sdk_operation_writes: fn(&str) -> Option<bool>,
) -> Option<bool> {
    let receipt = match detail {
        ToolDetail::Macro { output, .. } => output.as_ref()?,
        ToolDetail::Other { result, .. } => result.as_ref()?,
        _ => return None,
    };
    let activity = receipt.get("activity")?.as_array()?;
    let mut changed = Some(false);
    for call in activity {
        match call["status"].as_str() {
            Some("completed") => {
                let label = call["label"].as_str()?;
                match sdk_operation_writes(label) {
                    Some(true) => return Some(true),
                    Some(false) => {}
                    None => changed = None,
                }
            }
            Some("failed") => {}
            _ => changed = None,
        }
    }
    // The receipt stops recording at 128 observations. Beyond that point a
    // missing write cannot prove this tool stayed read-only.
    changed.filter(|_| activity.len() < 128)
}

fn classify_stop(stop: &StopReason) -> RoutineActionStatus {
    let failure = match stop {
        StopReason::EndTurn => return RoutineActionStatus::Succeeded,
        StopReason::Cancelled => RoutineFailureReason::Cancelled,
        StopReason::Refusal => RoutineFailureReason::Refusal,
        StopReason::MaxTokens => RoutineFailureReason::MaxTokens,
        StopReason::MaxTurnRequests => RoutineFailureReason::MaxTurnRequests,
        StopReason::Failed { .. } => RoutineFailureReason::RuntimeError,
        StopReason::Other { .. } => RoutineFailureReason::UnknownStopReason,
    };
    RoutineActionStatus::Failed(failure)
}

#[cfg(test)]
mod test;
