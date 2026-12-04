---
pr: 11024
title: "fix(agent-sessions): gate web and help tools in scoped sessions"
date: 2026-11-17
area: "agent-sessions"
crates:
  - "agent_correlation"
  - "agent_harness_service"
  - "agent_inmem"
paths:
  - "crates/agent_correlation/AGENTS.md"
  - "crates/agent_correlation/src/scope.rs"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/outbound/rig_engine/test.rs"
  - "crates/agent_inmem/src/rig_engine.rs"
  - "services/agent_harness_service/src/code_mode/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent-sessions): gate web and help tools in scoped sessions

[#11024](https://github.com/macro-inc/macro/pull/11024), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Scoped agent sessions could still use `WebSearch`, `WebFetch` and `SelfKnowledge`, past the code-only tool allowlist their scope gate enforces. The scoped sessions are runs that send nothing (an accepted suggestion's run) and suggestion generations.

## Fix

- `GatedToolSet` (`crates/agent_inmem/src/rig_engine.rs`) now asks the tool gate about every native tool outside the always-ungated ones (`AskUser`, `SearchTools`, `LoadTools`, `ReadToolResult`).
- Tools that use nobody's access still take no `acting_as` and wait for no owner approval. `OwnerApprovalGate` answers `Run` for them as before, so unscoped sessions behave the same.
- `ScopedToolGate` already refuses them: `native_tool_allowed` lists only code mode's and finding tools. A harness test now pins that for both scopes.
- `POST /web/fetch` and `POST /web/search` join `SENDS` (`crates/agent_correlation/src/scope.rs`), so a no-send run's code (`macro.web.fetch`/`macro.web.search` from `ExecuteCode`) is refused them too. The SDK guard test treats `/web/` paths as send-like. Generation sessions were already refused them.
- Every web or help tool call now makes one scope read, as native tools already do; when the scope can't be read the call is refused.
- `agent_egress::domain::approval::spends_owner_access` and its list are unchanged. The list decides owner approval and `acting_as`; it has no billing meaning.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
