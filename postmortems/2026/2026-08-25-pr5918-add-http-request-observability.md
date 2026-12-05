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
source: enriched
---

# fix(agent-harness): add HTTP request observability

[#5918](https://github.com/macro-inc/macro/pull/5918), merged 2026-08-25.

## Symptom

Agent control requests returned HTTP 500 after a resumed harness stopped responding, but those responses could not be queried directly in telemetry.

## Root cause

`agent_harness_service/src/api.rs` lacked the standard request tracing layer, and request spans did not record Axum's matched route.

## Fix

`api.rs` installs `MacroRequestIdAndTracingLayer` outside the health route. `macro_tower_layers/src/lib.rs` records `http.route` from `MatchedPath`, and `agent_session/src/inbound/axum_router.rs` records the control action on its handler span.

## How it was found

Traces showed the resume request being written with no response before timeout and disconnect. The investigation found no corresponding HTTP status telemetry.

## Prevention

`crates/macro_tower_layers/src/test.rs` checks the matched route template and the request span's structured fields.

## Prior art

None found.
