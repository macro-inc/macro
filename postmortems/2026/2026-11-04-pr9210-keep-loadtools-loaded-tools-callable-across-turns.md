---
pr: 9210
title: "fix(agents): keep LoadTools-loaded tools callable across turns"
date: 2026-11-04
area: "agents"
crates:
  - "agent"
  - "agent_inmem"
  - "ai_tools"
  - "ai_toolset"
paths:
  - "crates/agent/AGENTS.md"
  - "crates/agent/src/agent_loop.rs"
  - "crates/agent/src/hook.rs"
  - "crates/agent/src/test/agent_loop/test_prompt_cache.rs"
  - "crates/agent/src/test/agent_loop/test_tool_search.rs"
  - "crates/agent_inmem/src/domain/agent.rs"
  - "crates/agent_inmem/src/domain/agent/test.rs"
  - "crates/ai_tools/src/search_tools.rs"
  - "crates/ai_tools/src/search_tools/test.rs"
  - "crates/ai_toolset/AGENTS.md"
  - "crates/ai_toolset/src/tool_search.rs"
  - "crates/ai_toolset/src/tool_search/test.rs"
severity: user-facing
source: backfilled
---

# fix(agents): keep LoadTools-loaded tools callable across turns

[#9210](https://github.com/macro-inc/macro/pull/9210), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

In an agent session started from a channel thread, a turn died with `PromptError: UnknownToolCall: model attempted to call unknown or disallowed tool ReadInitiative`, although an earlier turn had loaded `ReadInitiative` with `LoadTools`. The thread then showed that raw error, tool lists included, as the agent's reply.

Two causes:

- A `Session` is rebuilt every turn and reloaded only the catalog tools the history had *called*. A tool loaded on an earlier turn and not yet called was gone. Calling it fell into invalid-call recovery. Before #9164, that recovery shared a two-retry budget with every other retry, so it could run out and fail the turn.
- `agent_inmem` wrote `"The agent stopped on an error: {raw error}"` as agent text. The harness treats a turn's last text as its answer and posts it to the thread.

Macro tasks:
- MACRO-4332

https://macro.com/app/task/01a1885a-4033-73a9-9eae-c66b1ec96071

## Fix

- `agent::Session::send_message` reloads every catalog tool the history called **or** loaded. It reads which tools each `SearchTools`/`LoadTools` call loaded from that call's result, and records the load against that call. Anthropic requests then reference the tool from the same result as on the live turn, so the replayed prefix still matches the cache.
- The `SearchTools`/`LoadTools` response types (`ToolMatch`, `SearchToolsResponse`, `LoadToolsResponse`) move from `ai_tools` to `ai_toolset::tool_search`, with `tools_loaded_by`. The agent loop reads loads with the same types the tools write; `agent` can't depend on `ai_tools`. A test in `ai_tools` pins the tool names to the shared constants.
- A failed in-memory turn now ends with a fixed sentence, "I ran into an error and stopped before finishing.", set apart from any text the turn ended on. The raw error stays on the prompt's JSON-RPC error, where the log and traces keep it. A thread reply therefore reads as a stopped turn, not an error dump.
- Tests: a two-turn regression where `LoadTools` loads `ReadInitiative` on turn one and turn two calls it on its first request with no recovery round. The prompt-cache replay test now loads a tool. An `agent_inmem` test covers a failed turn's reply.

Decisions:

- `ReplyOutcome::of_turn` still treats a failed turn that has text as answered; an existing test asserts it on purpose. The fix goes at the source of the text instead.
- Calling a catalog tool that isn't loaded was already recoverable (auto-load and retry, #9164). Names that exist nowhere still fail the turn after two corrective retries. That bound stays, and the failed turn now reads as above.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/agent/src/test/agent_loop/test_prompt_cache.rs`
- `crates/agent/src/test/agent_loop/test_tool_search.rs`

## Prior art

_not recorded_
