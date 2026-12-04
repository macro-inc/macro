---
pr: 8871
title: "fix(agent): cut oversized tool results for the model in agent sessions"
date: 2026-10-27
area: "agent"
crates:
  - "agent"
  - "agent_inmem"
paths:
  - "crates/agent/AGENTS.md"
  - "crates/agent/src/agent_loop.rs"
  - "crates/agent/src/convert.rs"
  - "crates/agent/src/hook.rs"
  - "crates/agent/src/lib.rs"
  - "crates/agent/src/test/mod.rs"
  - "crates/agent/src/test/test_hook.rs"
  - "crates/agent/src/test/test_tool_result_limit.rs"
  - "crates/agent/src/tool_result_limit.rs"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/rig_engine.rs"
severity: user-facing
source: backfilled
---

# fix(agent): cut oversized tool results for the model in agent sessions

[#8871](https://github.com/macro-inc/macro/pull/8871), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

In-memory agent sessions put every tool result into the model's context whole. Some tools return results of up to 12 MB: Datadog, GitHub, Google Drive and Notion MCP tools, `WebFetch`, and `DescribeCodeTools`. Two such calls can overflow the context window. The provider then refuses the request and the turn fails as a generic "Internal error":

```
CompletionError: HttpError: 400 ... "prompt is too long: 1420771 tokens > 1000000 maximum"
```

In the last 14 days of prod, 62 of 223 runtime error responses (28%) were context overflows like this: 24 on Anthropic and 38 on Gemini. All of them came from the in-memory harness. Claude Code, Codex and Cursor sessions cap tool output inside their own loops.

Example: session `01a178a7-76bc-7dd8-9cde-c1de4f654d38` had two `datadog-search-logs` results of 710 KB and 976 KB, and its next model call was rejected at 1.42M tokens.

## Fix

The limit follows Claude Code's approach: a fixed size cap, with the full result kept so the agent can read the rest.

```
tool result ──► StreamBridge hook ──► stream / ACP / log / history: whole result
                     │
                     └─► model: ≤ 80k chars whole
                                 > 80k: first 16k chars + note
                                        "Call ReadToolResult with tool_call_id "…" and offset 16000"

later turn: history ──► to_rig_messages_limited ──► same cut, same note
                                                     (full text kept again for ReadToolResult)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/agent/src/test/test_hook.rs`
- `crates/agent/src/test/test_tool_result_limit.rs`

## Prior art

_not recorded_
