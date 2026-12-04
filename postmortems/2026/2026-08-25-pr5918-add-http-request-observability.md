---
pr: 5918
title: "fix(agent-harness): add HTTP request observability"
date: 2026-08-25
area: "agent-harness"
crates:
  - "agent_harness_service"
  - "agent_session"
  - "macro_tower_layers"
paths:
  - "Cargo.lock"
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/macro_tower_layers/Cargo.toml"
  - "crates/macro_tower_layers/src/lib.rs"
  - "crates/macro_tower_layers/src/test.rs"
  - "services/agent_harness_service/Cargo.toml"
  - "services/agent_harness_service/src/api.rs"
severity: user-facing
source: backfilled
---

# fix(agent-harness): add HTTP request observability

[#5918](https://github.com/macro-inc/macro/pull/5918), merged 2026-08-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- install the standard HTTP request tracing layer on `agent_harness_service`
- record low-cardinality `http.route` values for Datadog endpoint grouping
- include safe agent action names on control spans
- retain the standard request-level failure event alongside detailed handler/domain errors
- exclude health checks from request tracing

## How it was found

_not recorded_

## Prevention

- `cargo test -p macro_tower_layers`
- `cargo test -p agent_session`
- `cargo check -p agent_harness_service`
- `cargo fmt --all -- --check`
- `git diff --check`

## Prior art

_not recorded_
