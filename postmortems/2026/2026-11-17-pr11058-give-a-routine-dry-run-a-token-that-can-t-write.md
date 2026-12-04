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
source: backfilled
---

# fix(routines): give a routine dry run a token that can't write

[#11058](https://github.com/macro-inc/macro/pull/11058), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

A code upgrade dry-runs a model-rewritten routine step before saving it, both when a run finds stale code and in the startup sweep across every stale enabled routine. The dry run used the owner's real token: only the Deno process held its writes back, so code that got past that check wrote as the owner, before anyone had reviewed the rewrite.

## Fix

- New `SessionScope::DryRun` (`dry_run`): reads by method plus the SDK's POST reads (`POST_READS`), nothing else, and no sharing.
- `mint_for_routine` takes an optional scope, and `RoutineCredentials::mint` takes `dry_run`. `routine_claims` picks the agent and scope in one place, so a dry run's token signs `agent_scope: dry_run`.
- Every SDK host already enforces the signed claim (`propagate` / `enforce_signed_scope`), so the refusal holds whatever happens in the process. A service still on older code reads an unknown scope as read-only, so this is safe during a rolling deploy.
- `the_dry_run_scope_is_every_sdk_read_and_no_write` holds the scope to the SDK catalog. `a_dry_run_token_is_refused_every_write` sends the minted token straight to a service, outside the realm.

**Depends on the shared-credential fix.** Today the signed scope can be skipped when a request carries different credentials in its query and its cookie: the scope check and authorization read different ones. The route-policy work's first PR makes both sides read one `RequestCredential` and answers differing credentials with 400. Until that lands, the `dry_run` scope (like `generation` and `no_send`) holds only for requests with one credential.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
