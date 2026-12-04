---
pr: 9513
title: "fix(mcp): give ChatGPT the standard tools under ai-code-mode"
date: 2026-11-04
area: "mcp"
crates:
  - "agent_harness_service"
paths:
  - "services/agent_harness_service/src/public_mcp/tool_service.rs"
  - "services/agent_harness_service/src/public_mcp/tool_service/test.rs"
severity: user-facing
source: backfilled
---

# fix(mcp): give ChatGPT the standard tools under ai-code-mode

[#9513](https://github.com/macro-inc/macro/pull/9513), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

OpenAI's plugin review bans generic executors ("Expose each operation as its own tool"). On prod, a ChatGPT connection for a flagged user lists only `ExecuteCode`, `DescribeCodeTools` and `ReadCodeDocs`, so the Macro plugin can't pass the review or its automated tool scan.

## Fix

`AuthenticatedToolService::tool_mode` returns `Standard` when the caller is an OAuth client registered as "ChatGPT", whatever the flag says. So does an OAuth token with no recorded client, which fails closed: a client without a name loses code mode until its next refresh records one (an hour at most). `initialize`, `tools/list` and `tools/call` all go through it, so ChatGPT can't call the code tools either. Other clients are unchanged.

ChatGPT callers also never see, and can't call, the six tools that run code or hand an open-ended task to an agent: `BashCodeExecution`, `TextEditorCodeExecution`, `Subagent`, `DispatchCodingAgent`, `CreateAgentSession`, `ManageAgentSession`. The standard list includes them, and the guidelines refuse them just as they do `ExecuteCode`.

The name is self-reported. That's fine here: it picks a presentation and grants nothing, and a client claiming to be ChatGPT only loses code mode and those tools. "ChatGPT" is the name ChatGPT really registers: `triggered_via` on a comment written through it on prod.

## How it was found

_not recorded_

## Prevention

- `chatgpt_lists_standard_tools_for_a_flagged_user`, `chatgpt_cannot_run_code_for_a_flagged_user`, `chatgpt_cannot_call_a_hidden_tool`, `tools_hidden_from_chatgpt_still_exist`. Not run locally (needs a Postgres query cache for the crate's test build); CI runs them.
- `cargo check -p agent_harness_service` passes.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
