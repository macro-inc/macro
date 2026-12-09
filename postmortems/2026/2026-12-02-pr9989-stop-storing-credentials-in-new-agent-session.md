---
pr: 9989
title: "fix(agents): stop storing credentials in new agent session frames"
date: 2026-12-02
area: "agents"
crates:
  - "agent_fold"
  - "agent_harness"
  - "agent_session"
  - "agent_session_realtime"
  - "complete_graph"
  - "folds"
paths:
  - "crates/agent_harness/src/domain/model/test.rs"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/model.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/service/test.rs"
  - "crates/agent_session/src/domain/session/actors.rs"
  - "crates/agent_session/src/domain/session/credentials.rs"
  - "crates/agent_session/src/domain/session/credentials/test.rs"
  - "crates/agent_session/src/domain/session/mod.rs"
  - "crates/agent_session/src/domain/session/session.rs"
  - "crates/agent_session/src/domain/session/tests.rs"
  - "crates/agent_session/src/inbound/axum_router/test.rs"
  - "crates/agent_session/src/inbound/axum_router/test/log_credentials.rs"
  - "crates/agent_session/src/outbound/connection_gateway_realtime.rs"
  - "crates/agent_session/src/outbound/connection_gateway_realtime/test.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/test.rs"
  - "crates/agent_session_realtime/src/outbound/redis_stream/test.rs"
  - "crates/complete_graph/src/edges/test.rs"
  - "crates/folds/agent_fold/AGENTS.md"
  - "crates/folds/agent_fold/src/domain/log.rs"
  - "crates/folds/agent_fold/src/domain/log/test.rs"
severity: user-facing
source: enriched
---

# fix(agents): stop storing credentials in new agent session frames

[#9989](https://github.com/macro-inc/macro/pull/9989), merged 2026-12-02.

## Symptom

New agent session logs could retain credentials delivered to the runtime during session setup.

## Root cause

The storage and reader representation serialized session-opening request parameters directly.

## Fix

Apply `redact_stored_frame` when serializing log messages, while preserving the runtime's separate setup data. Remove current session credential values from inbound frames before storing them.

## How it was found

_not recorded_

## Prevention

Added serialization and log read coverage in `agent_harness/src/domain/model/test.rs` and `agent_session/src/inbound/axum_router/test/log_credentials.rs`.

## Prior art

None found.
