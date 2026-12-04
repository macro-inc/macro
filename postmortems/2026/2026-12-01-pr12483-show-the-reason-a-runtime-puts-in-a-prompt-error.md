---
pr: 12483
title: "fix(agents): show the reason a runtime puts in a prompt error's data"
date: 2026-12-01
area: "agents"
crates:
  - "agent_fold"
  - "agent_runtime_protocol"
  - "agent_session"
  - "folds"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-agent-fold/generated/types.ts"
  - "crates/agent_runtime_protocol/src/domain/turn.rs"
  - "crates/agent_runtime_protocol/src/domain/turn/test.rs"
  - "crates/agent_session/src/domain/session/telemetry.rs"
  - "crates/agent_session/src/domain/session/telemetry/test.rs"
  - "crates/folds/agent_fold/AGENTS.md"
  - "crates/folds/agent_fold/src/domain/fold/turn.rs"
  - "crates/folds/agent_fold/src/domain/model/part.rs"
  - "crates/folds/agent_fold/src/domain/test/fold.rs"
  - "packages/sdk/generated/agent-fold/index.ts"
severity: user-facing
source: enriched
---

# fix(agents): show the reason a runtime puts in a prompt error's data

[#12483](https://github.com/macro-inc/macro/pull/12483), merged 2026-12-01.

## Symptom

A failed self-hosted agent prompt could display only “Internal error” even when the runtime returned a reason.

## Root cause

The fold and prompt telemetry used the JSON-RPC error's generic message and ignored readable details in its data field.

## Fix

`failure_message` in `agent_runtime_protocol/src/domain/turn.rs` extracts and bounds a readable detail. The fold and invocation telemetry use that message, and structured failure notices still render through their existing path.

## How it was found

An affected self-hosted session and its invocation span both showed the generic refusal.

## Prevention

`crates/agent_runtime_protocol/src/domain/turn/test.rs`, `crates/agent_session/src/domain/session/telemetry/test.rs`, and `crates/folds/agent_fold/src/domain/test/fold.rs` cover error detail propagation.

## Prior art

None found.
