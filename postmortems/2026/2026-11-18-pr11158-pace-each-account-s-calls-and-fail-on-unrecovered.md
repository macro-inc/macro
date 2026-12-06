---
pr: 11158
title: "fix(connected-apps): pace each account's calls and fail on unrecovered 429s"
date: 2026-11-18
area: "connected-apps"
crates:
  - "agent_code_mode"
  - "agent_egress"
  - "agent_harness_service"
  - "sdk"
paths:
  - ".agents/rules/rust/code.md"
  - "Cargo.lock"
  - "crates/agent_code_mode/AGENTS.md"
  - "crates/agent_code_mode/src/domain/models.rs"
  - "crates/agent_code_mode/src/inbound/axum_router.rs"
  - "crates/agent_code_mode/src/inbound/axum_router/test.rs"
  - "crates/agent_egress/AGENTS.md"
  - "crates/agent_egress/Cargo.toml"
  - "crates/agent_egress/src/domain/error.rs"
  - "crates/agent_egress/src/domain/service/actor.rs"
  - "crates/agent_egress/src/domain/service/test/actor.rs"
  - "crates/agent_egress/src/inbound/axum_router.rs"
  - "crates/agent_egress/src/outbound/actor_mcp.rs"
  - "crates/agent_egress/src/outbound/actor_mcp/test.rs"
  - "crates/agent_egress/src/outbound/budgeted_mcp.rs"
  - "crates/agent_egress/src/outbound/budgeted_mcp/test.rs"
  - "crates/agent_egress/src/outbound/mod.rs"
  - "packages/sdk/src/entities/connected-apps/connected-app.ts"
  - "packages/sdk/src/entities/connected-apps/namespace.ts"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/code_mode/connected_apps.rs"
  - "services/agent_harness_service/src/code_mode/connected_apps/test.rs"
  - "services/agent_harness_service/src/lib.rs"
severity: user-facing
source: enriched
---

# fix(connected-apps): pace each account's calls and fail on unrecovered 429s

[#11158](https://github.com/macro-inc/macro/pull/11158), merged 2026-11-18.

## Symptom

Connected-app calls could hit bursts of HTTP 429 responses or time out while the overall code execution still reported success.

## Root cause

Concurrent calls and scheduled routines shared an upstream account without admission pacing. The egress path converted rate limits into generic tool results.

## Fix

The budgeted MCP client paces each account, retries according to `Retry-After`, and surfaces exhausted limits as a typed 429. Code execution records unrecovered rate limits as failures.

## How it was found

Production logs showed repeated upstream 429s within individual executions, including an execution that timed out.

## Prevention

`crates/agent_egress/src/outbound/budgeted_mcp/test.rs` and `services/agent_harness_service/src/code_mode/connected_apps/test.rs` cover pacing and exhausted limits.

## Prior art

None found.
