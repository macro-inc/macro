---
pr: 11058
title: "fix(routines): give a routine dry run a token that can't write"
date: 2026-11-17
area: "routines"
crates:
  - "agent_correlation"
  - "agent_egress"
  - "agent_harness_service"
  - "code_execution"
  - "macro_auth"
  - "macro_authorization"
  - "mcp_auth_proxy"
  - "static_file_service"
paths:
  - "crates/agent_correlation/AGENTS.md"
  - "crates/agent_correlation/src/inbound/test.rs"
  - "crates/agent_correlation/src/scope.rs"
  - "crates/agent_correlation/src/scope/test.rs"
  - "crates/agent_egress/AGENTS.md"
  - "crates/agent_egress/src/outbound/macro_mcp.rs"
  - "crates/agent_egress/src/outbound/macro_mcp/test.rs"
  - "crates/code_execution/README.md"
  - "crates/macro_auth/AGENTS.md"
  - "crates/macro_authorization/AGENTS.md"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/code_mode.rs"
  - "services/agent_harness_service/src/code_mode/test.rs"
  - "services/agent_harness_service/src/cognition/api/tool_selection.rs"
  - "services/agent_harness_service/src/routine_code.rs"
  - "services/agent_harness_service/src/routine_code/test.rs"
  - "services/mcp_auth_proxy/AGENTS.md"
  - "services/static_file_service/AGENTS.md"
severity: user-facing
source: enriched
---

# fix(routines): give a routine dry run a token that can't write

[#11058](https://github.com/macro-inc/macro/pull/11058), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Routine code upgrade validation minted an owner credential for dry runs, with write restrictions held only in the local sandbox.

## Fix

The routine mint path signs a `DryRun` scope for validation. SDK hosts enforce read-only operations through the signed scope so the credential cannot authorize writes.

## How it was found

_not recorded_

## Prevention

`agent_correlation/src/scope/test.rs`, `src/inbound/test.rs`, and `agent_egress/src/outbound/macro_mcp/test.rs` cover scope rules, enforcement, and routine minting.

## Prior art

None found.
