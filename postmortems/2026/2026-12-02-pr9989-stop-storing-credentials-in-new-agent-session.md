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
source: backfilled
---

# fix(agents): stop storing credentials in new agent session frames

[#9989](https://github.com/macro-inc/macro/pull/9989), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Session-opening frames carry the MCP credentials a runtime needs, and nothing that reads the session log needs them, so new log rows should not store them.

## Fix

`Message` serialization, which storage and every reader (HTTP, GraphQL, gateway realtime, Redis) go through, applies `redact_stored_frame`: allowlisted server-to-runtime methods keep their params, session-opening requests keep an allowlisted subset with an empty `mcpServers`, and any other method loses its params; inbound runtime frames also have the session's current MCP header values replaced before they are stored. This is fix-forward only: existing rows are not rewritten and there is no backfill job.

## How it was found

_not recorded_

## Prevention

Added tests for each writer and reader (single and batched Postgres writes, the session actor's opening frames, HTTP log for non-owner and public viewers, GraphQL, gateway realtime, Redis stream, inbound value scrub, an agent with no MCP servers). Ran `cargo test -p agent_fold -p agent_session` against a local MacroDB, plus `just check`.

## Prior art

_not recorded_
