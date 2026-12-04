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
source: backfilled
---

# fix(connected-apps): pace each account's calls and fail on unrecovered 429s

[#11158](https://github.com/macro-inc/macro/pull/11158), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Code-execution programs call connected apps through
`POST …/code-executions/{execution}/connected-apps/{kind}/{key}/calls`. A program that
`Promise.all`s a call (or three) per item over a whole list, plus scheduled routines that start at
the same minute, sends hundreds of calls at once through one account. Over two weeks of production
logs, one upstream MCP endpoint answered **1,678 HTTP 429s, all with `Retry-After: 1`**: 433 in a
single 30 s execution, which then timed out.

Each 429 became a generic `isError` result ("outcome may be unknown"). Seven of the eight affected
executions were recorded as **succeeded**, so programs that never read `isError` returned partial
data as if it were complete. Nothing waited out `Retry-After`; rmcp lets 16 posts per pooled session
go out at once, and nothing coordinated an account's concurrent executions.

## Fix

```
program ─► harness /calls ─► egress exchange_as ─► approvals ─► BudgetedMcpTransport ─► HttpActorMcpTransport ─► upstream
                                                                 │ lane = account + upstream URL + scope headers
                                                                 │ ≤4 in flight, starts ≥100 ms apart
                                                                 │ 429 → lane-wide cooldown (Retry-After + jitter), retry
                                                                 └ no start after 25 s → RateLimited
RateLimited ─► CodeModeError::ConnectedAppRateLimited ─► HTTP 429 + Retry-After ─► SDK throws
```

The budget wraps only `tools/call` sends, after credential resolution and owner approvals, so a call
waiting on a person never holds a permit and a retry never asks for approval twice. Retrying is safe
because a 429 is refused before the call runs. Lanes are in memory, **per harness instance**, so each
replica grants its own budget. The existing `rate_limit` crate is a Redis allow/deny counter and has
no queue or cooldown; sharing lanes across replicas would mean adding Redis, which is left as a
follow-up.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
