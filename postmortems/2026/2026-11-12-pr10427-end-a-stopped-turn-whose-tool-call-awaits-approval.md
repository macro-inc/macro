---
pr: 10427
title: "fix(agents): end a stopped turn whose tool call awaits approval"
date: 2026-11-12
area: "agents"
crates:
  - "agent_inmem"
  - "mcp_toolset"
paths:
  - "Cargo.lock"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/outbound/approval_gate/test.rs"
  - "crates/agent_inmem/src/outbound/rig_engine/test.rs"
  - "crates/agent_inmem/src/rig_engine.rs"
  - "crates/mcp_toolset/AGENTS.md"
  - "crates/mcp_toolset/Cargo.toml"
  - "crates/mcp_toolset/src/toolset.rs"
  - "crates/mcp_toolset/src/toolset/test.rs"
severity: user-facing
source: backfilled
---

# fix(agents): end a stopped turn whose tool call awaits approval

[#10427](https://github.com/macro-inc/macro/pull/10427), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

A teammate other than the owner can ask an in-process agent to act as the owner. The tool call is then held for the owner's approval. If Stop was pressed while it was held, the turn didn't end. Only Decline ended it, or the 300 s stall watchdog. The agent loop cancels cooperatively and waits for running tools, and neither path that can hold a call watched the turn's cancel token:

- Macro's native tools, gated in-process by `GatedToolSet`.
- Code mode's `ExecuteCode` and other harness-internal tools, which the in-process agent calls over MCP through `RemoteMcpToolSet`. Here the hold sits server-side, in code mode's `approve_run`, and it ends only when the client cancels the request.

Found while testing #10311 end to end.

## Fix

- `mcp_toolset`: `RemoteMcpToolSet::dispatch_tool_call` races the call against `request_context.cancel`. rmcp sends `notifications/cancelled` when a call is dropped, so the server's request token fires and `approve_run` gives up. That drops its hold, and the existing `CancelOnDrop` resolves the approval row as `cancelled`. The resolved frame is announced, so the "Approval needed" card does not linger. `ReleaseHeldCallsOnTurnEnd` (agent_harness) also releases anything still pending when the turn ends.
- Stop also cancels an `ExecuteCode` program that is already running past approval. The harness's internal MCP server hands the request token to code mode, and code mode cancels the execution with it.
- For external MCP servers, Stop abandons a call the server may already have carried out. The model is told: "Stopped before the tool replied; the server may still have completed it." That way it doesn't assume nothing happened and repeat the work.
- `agent_inmem`: `check_unless_cancelled` races the gate against the cancel token at both native-tool sites, `GatedToolSet` and the reviewed user-tool authorizer. `GatedToolSet` also refuses a call when the turn was cancelled before dispatch. That covers a verdict that lands just before Stop.
- Tests:
  - A duplex rmcp server whose tool waits for cancellation: the call returns the stop message on cancel, the server sees the cancellation, and a second call on the same session still works.
  - `GatedToolSet` with a held gate: it returns the cancel refusal.
  - `OwnerApprovalGate` over the in-memory store: dropping a held check leaves the approval `cancelled`, and a later Approve gets `NotPending`.
- Docs: gotchas in `crates/agent_inmem/AGENTS.md` and `crates/mcp_toolset/AGENTS.md`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
