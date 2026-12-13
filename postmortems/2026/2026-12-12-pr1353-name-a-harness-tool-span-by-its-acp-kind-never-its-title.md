---
pr: 1353
title: "fix(agent-sessions): name a harness tool span by its ACP kind, never its title"
date: 2026-12-12
area: "agent-sessions"
crates:
  - "agent_session"
paths:
  - "crates/ai/sessions/agent_session/core/src/session/telemetry.rs"
  - "crates/ai/sessions/agent_session/core/src/session/telemetry/test.rs"
  - "docs/runbooks/agent-sessions.md"
severity: internal
source: written
---

# fix(agent-sessions): name a harness tool span by its ACP kind, never its title

[#1353](https://github.com/macro-inc/macro-internal/pull/1353).

## Symptom

Agent session `execute_tool` spans in Datadog were named after full shell
commands and file paths, and the same text became the `tool` label of the
derived `macro_agent_tool_*` metrics.

## Root cause

When a harness reports no tool name (Codex shell calls, some read and patch
calls), `agent_fold_core::harness::tool_name` falls back to the ACP title, and
the session's GenAI projector used that name for the span name and
`gen_ai.tool.name`. The title is what the call does: content, and unbounded.
`macro.genai.tool.title` was also recorded regardless of the content policy.

## Fix

The projector names the span from the reported name, a title that is a tool's
name (MCP-shaped, or one identifier on a non-command call), else the ACP kind.
The title attribute follows the content policy. The fold keeps its own naming.

## How it was found

Grouping prod `execute_tool` spans by name while tracing the tool-failure alert.

## Prevention

Unit test `a_tool_without_a_reported_name_is_named_by_its_kind_not_its_title`.

## Prior art

None found.
