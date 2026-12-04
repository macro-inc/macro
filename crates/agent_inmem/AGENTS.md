# agent_inmem

## What it is

Agent sessions run in-process: the agent side of ACP behind the same
contract as `agent_harness`'s sandboxed containers, so a session starts in
milliseconds and session log, fold and UI code stay runtime-agnostic.

## Start here

- `src/rig_engine.rs`: `RigTurnEngine`, the composition root that runs one
  turn over `agent::AgentLoop` and the Macro toolset.
- `src/domain/engine.rs`: the `TurnEngine` port `rig_engine` fills.
- `src/outbound/manager.rs`: `InMemAgentManager`, per-session agent tasks,
  `teardown` and the idle release gate `rebuilds_identically`.
- `src/domain/admission.rs`, `src/outbound/approval_gate.rs`: turn funding
  and tool-approval gating.
- `src/domain/replay.rs`, `src/domain/session.rs`: log replay, session state.
- `src/outbound/rig_engine/`: the opener, unseen-turn prompt and prompt-cache
  measurements.

## Scope

- Owns: the in-process agentic loop, model selection, turn funding, tool
  gating, replay.
- Not here: sandboxed sessions → `crates/agent_harness`; ACP shapes →
  `crates/agent_runtime_protocol`; the session entity → `crates/agent_session`.

## Boundaries

- Depends on: `agent`, `ai_toolset`, `agent_egress`, `ai_billing`, `ai_usage`, `agent_api_keys`.
- Used by: `agent_harness_service`, its sole host.

## Recipes

- Add a tool gate or admission check: `src/domain/tool_gate.rs` or
  `src/domain/admission.rs` → `src/outbound/approval_gate.rs`.

## Checks

- `cargo test -p agent_inmem`
- Prompt cache: `measure_prompt_cache_turns` and
  `measure_openai_prompt_cache_turns` (`src/outbound/rig_engine/measure_prompt_cache.rs`).

## Gotchas

- Idle release needs the rebuilt model context to equal the live one: a
  replay change that drifts stops sessions releasing; the manager tests guard
  it. Replay skips presented cards (`agent_session::domain::model::is_presented`).
- Replay names tool calls by `_meta.macro.toolName`, not the ACP title, and
  strips a failed turn's failure reply. Build turn messages with
  `to_rig_messages_limited`, never `to_rig_messages`.
- Every turn is funded through `fund_turn` (the agent's own key, or Macro
  usage against the owner's allowance); usage rows carry `agent_session_id`.
- Every MCP tool not from `macro_internal` goes through
  `NativeToolGate::refuse_remote_mcp`. Tell the internal server by
  `RemoteMcpToolSet::server_of`, never by the mangled name.
- Tools using account access require `acting_as: requester | owner`; the gate
  asks for owner approval only when that account differs from the requester.
  Native tools using nobody's access still ask the gate.
- A held approval watches `request_context.cancel` (`check_unless_cancelled`),
  or a stopped turn stays alive.
- Conversation turns always run code mode: a catalog without the
  `mcp__macro_internal__` code tools fails the turn (`code_tools_listed`).
  Keep `NameSearch`, `ContentSearch` and `ListEntities` native; `ReadChat`
  stays out of both runtime catalogs.
- Background sessions with instructions run unseen (`outbound/rig_engine/unseen.md`,
  `unseen::CodeModeOnly`, low effort, no opener, docs or skills).
- `rig_engine::system_prompt` holds only stable text, most stable first. Turn
  documentation rides on the request that received it (`domain::turn_docs`);
  never edit or drop an earlier request's documentation, or the whole
  conversation misses the prompt cache.
- Results over `agent::ToolResultLimit` are cut for the model; `ReadToolResult` pages them.
- `auto` is a picker entry, not a model id: `AutoModelSelector` picks per turn
  and falls back to the simple model; resolve capabilities with `models::resolve`.
- Gemini turns replay signature state (`domain/gemini_replay.rs`); missing state replays unsigned.
- The opener (`outbound/rig_engine/opener.rs`) never reads instructions (`opener::NOT_OPENED`).
- Skill and entity routing (`auto-skills`) rank on the last two user messages;
  loaded skills live in memory (`SessionSkills`) and are lost on restart.
- The egress MCP client accepts only the configured egress bases.

## Related

- `crates/agent_harness/AGENTS.md`, `crates/agent_session/AGENTS.md`,
  `.agents/rules/rust/architecture.md`
