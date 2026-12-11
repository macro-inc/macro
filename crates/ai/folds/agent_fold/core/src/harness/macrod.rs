//! Macro's local daemon bridge (`macrod-herdr`, `macrod-adopted`, `macrod-mcp`).
//!
//! `macrod` bridges locally running coding agents (Claude Code, Codex, and
//! other CLI harnesses) into Macro over ACP. When `initialize` names the
//! wrapped CLI (`macrod-herdr-claude`, `macrod-herdr-codex`, …), that CLI's
//! own reader claims it directly. When `initialize` only names the bridge
//! (`macrod-herdr`, `macrod-adopted`, `macrod-mcp`), the session starts as
//! [`Harness::Macrod`](crate::model::Harness::Macrod) instead of
//! [`Harness::Unknown`](crate::model::Harness::Unknown), and refines to the
//! wrapped CLI as soon as a tool frame carries a recognizable `_meta`
//! namespace (`_meta.claudeCode`, `_meta.codex`, …).
//!
//! Even before refinement — or when reading a single frame directly through
//! `Harness::Macrod.reader()` — every frame method delegates to whichever
//! wrapped harness wrote that frame, falling back to [`generic`].

use lazy_regex::regex_is_match;
use serde_json::Value;

use super::{HarnessReader, SubagentInput, ToolFrame, claude_code, codex, generic};
use crate::model::{Harness, MessagePart, SubagentResult, ToolName, ToolUseId};

/// Reader for sessions announced by `macrod`'s generic bridge/multiplexer.
pub struct Macrod;

/// Pick the wrapped CLI reader that wrote `frame`, if its `_meta` identifies
/// one, else the harness-neutral reader.
fn delegate(frame: &ToolFrame<'_>) -> &'static dyn HarnessReader {
    match Harness::sniff(frame) {
        Some(harness) if !matches!(harness, Harness::Macro | Harness::Macrod) => harness.reader(),
        _ => &generic::Generic,
    }
}

impl HarnessReader for Macrod {
    fn announces(&self, name: &str) -> bool {
        regex_is_match!(r"(?i)^macrod(?:$|[^a-z0-9])", name)
    }

    fn reported_tool_name(&self, frame: &ToolFrame<'_>) -> Option<ToolName> {
        delegate(frame).reported_tool_name(frame)
    }

    fn terminal_output(&self, frame: &ToolFrame<'_>) -> Option<String> {
        delegate(frame).terminal_output(frame)
    }

    fn terminal_exit_code(&self, frame: &ToolFrame<'_>) -> Option<i32> {
        delegate(frame).terminal_exit_code(frame)
    }

    fn tool_input(&self, frame: &ToolFrame<'_>) -> Option<Value> {
        delegate(frame).tool_input(frame)
    }

    fn is_subagent(&self, name: &ToolName, frame: &ToolFrame<'_>) -> bool {
        delegate(frame).is_subagent(name, frame)
    }

    fn parent_tool_call(&self, frame: &ToolFrame<'_>) -> Option<ToolUseId> {
        delegate(frame).parent_tool_call(frame)
    }

    fn subagent_input(&self, frame: &ToolFrame<'_>) -> SubagentInput {
        delegate(frame).subagent_input(frame)
    }

    fn subagent_result(&self, frame: &ToolFrame<'_>) -> Option<SubagentResult> {
        delegate(frame).subagent_result(frame)
    }

    fn subagent_transcript(&self, frame: &ToolFrame<'_>) -> Vec<MessagePart> {
        delegate(frame).subagent_transcript(frame)
    }

    fn custom_answer_for(&self, name: &str, property: &Value) -> Option<String> {
        codex::Codex
            .custom_answer_for(name, property)
            .or_else(|| claude_code::ClaudeCode.custom_answer_for(name, property))
    }

    fn reported_elicitation_answer(&self, frame: &ToolFrame<'_>) -> Option<Value> {
        delegate(frame).reported_elicitation_answer(frame)
    }
}
