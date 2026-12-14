# agent_inmem

In-process agent sessions behind ACP (`agent_runtime_protocol`) and `agent_session`,
so log, fold, and UI stay runtime-agnostic. `src/rig_engine.rs` (`RigTurnEngine`) is
the composition root; `outbound/src/manager.rs` (`InMemAgentManager`) owns per-session
tasks and idle release. Layers: `core`, `inbound`, `outbound`.

## Checks

- `just rust-test -p agent_inmem_core -p agent_inmem_inbound -p agent_inmem_outbound`
- Prompt cache: `measure_prompt_cache_turns`, `measure_openai_prompt_cache_turns`
  (`inbound/src/rig_engine/measure_prompt_cache.rs`).

## Gotchas

- Idle release needs rebuilt context == live (`rebuilds_identically`): replay drift
  blocks release. Replay skips presented cards, names tool calls by
  `_meta.macro.toolName`, and strips failed turns' failure replies.
- Build messages with `to_rig_messages_replaying`, never `to_rig_messages`. Results
  over `agent::ToolResultLimit` are cut; `ReadToolResult` pages them. In-memory
  `HistoryEntry::Rounds` replays rounds/reasoning to the same model; dropping them
  misses the provider cache after that turn.
- Every turn is funded via `fund_turn`; usage rows carry `agent_session_id`.
- Non-`macro_internal` MCP tools go through `NativeToolGate::refuse_remote_mcp`.
  Identify the internal server by `RemoteMcpToolSet::server_of`, never mangled names.
- Account-access tools require `acting_as: requester | owner`; the gate asks owner
  approval only when they differ. Unauthenticated native tools still ask the gate.
  Held approvals watch `request_context.cancel` (`check_unless_cancelled`).
- Conversation turns always run code mode: missing `mcp__macro_internal__` code tools
  fail (`code_tools_listed`). Keep `NameSearch`, `ContentSearch`, `ListEntities`
  native; keep `ReadChat` out of both runtime catalogs.
- Background sessions with instructions run unseen (`unseen::CodeModeOnly`: low
  effort, no opener, docs, or skills).
- `rig_engine::system_prompt` keeps stable text first. Turn docs (`turn_docs`) and
  memory/integration changes (`session_prompt`, frozen at turn 1) ride on their request.
- `auto` is a picker entry (`AutoModelSelector`); resolve capabilities via `models::resolve`.
- Gemini turns replay signature state (`gemini_replay.rs`); missing state replays unsigned.
  Opener skips custom agents with instructions (`opener::NOT_OPENED`); `MACRO_NEW_BOT_ID` keeps it.
- Skill routing ranks on the last two user messages (`SessionSkills` is in-memory).
- The egress MCP client accepts only the configured egress bases.
- `AgentExperiments` + `ExperimentResolver` (`core/src/experiments.rs`) is the single
  composition boundary for experimental flags (`subagent-orchestrator`, `auto-skills`),
  resolved per turn in `RigTurnEngine` (zero network in `attach`/`rebuilds_identically`);
  child, unseen, and scoped turns clear `subagent_orchestrator` (scope checked only when ON).
