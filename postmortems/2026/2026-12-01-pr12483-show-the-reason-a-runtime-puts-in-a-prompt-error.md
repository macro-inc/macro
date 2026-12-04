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
source: backfilled
---

# fix(agents): show the reason a runtime puts in a prompt error's data

[#12483](https://github.com/macro-inc/macro/pull/12483), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

MACRO-6765: a self-hosted agent session failed with only "Internal error" and no reason.

## Fix

A failed prompt's message now appends the readable reason a runtime puts in the JSON-RPC error's `data` (a string, or a `details`/`message` field) in both the fold and the `invoke_agent` span, so a bare `-32603 "Internal error"` from codex-acp, Hermes or our in-memory agent says what went wrong; a `data` that is a `FailureNotice` still renders as the notice.

## How it was found

_not recorded_

## Prevention

- `failure_message` unit tests (string and object details, notices, unreadable data, empty message, a detail repeating the message, long detail cut on a char boundary).
- Fold tests: a bare `Internal error` with string or `details` data fails the turn with the detail; the existing unrelated-data test now expects the detail as the message, still with no notice.
- Telemetry test: a refused prompt's span error reads `Internal error: <data>`.
- `cargo test -p agent_runtime_protocol`, `-p agent_fold`, `-p agent_session --lib` (602 pass) and `just check` pass locally.

## Prior art

_not recorded_
