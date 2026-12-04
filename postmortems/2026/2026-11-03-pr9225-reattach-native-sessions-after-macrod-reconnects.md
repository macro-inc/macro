---
pr: 9225
title: "fix(macrod): reattach native sessions after macrod reconnects"
date: 2026-11-03
area: "macrod"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "agent_session"
  - "coding_agent_worker"
paths:
  - ".sqlx/query-03c32e58e85365fdb5339194dc3c24a2fdc0c8dc6b0a4b7574e024db739193ed.json"
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/model.rs"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/domain/service.rs"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_harness/src/domain/service/test/reattach.rs"
  - "crates/agent_harness/src/inbound/runtime_gateway.rs"
  - "crates/agent_harness/src/outbound/runtime_registry.rs"
  - "crates/agent_harness/src/outbound/runtime_registry/test.rs"
  - "crates/agent_harness/src/testing/helpers/agent.rs"
  - "crates/agent_session/src/domain/connection.rs"
  - "crates/agent_session/src/domain/connection/test.rs"
  - "crates/agent_session/src/domain/session/mod.rs"
  - "crates/agent_session/src/domain/session/session.rs"
  - "crates/agent_session/src/domain/session/types.rs"
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/fixtures/live_herdr.sh"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
  - "crates/coding_agent_worker/src/herdr/store.rs"
  - "crates/coding_agent_worker/src/herdr/store/test.rs"
  - "services/agent_harness_service/Cargo.toml"
  - "services/agent_harness_service/src/harness_bindings.rs"
  - "services/agent_harness_service/src/harness_bindings/test.rs"
  - "services/agent_harness_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(macrod): reattach native sessions after macrod reconnects

[#9225](https://github.com/macro-inc/macro/pull/9225), merged 2026-11-03.

## Symptom

Native Herdr sessions stopped forwarding their transcript after the daemon restarted or the gateway reconnected.

## Root cause

Each connection started a fresh adapter whose observers began only after an ACP session load or creation. The harness bound sessions lazily and did not load them again on reconnect.

## Fix

Have `RuntimeConnection` list live sessions after the shared ACP handshake. Have `AgentHarnessService::reattach_live_sessions` restore the listed sessions bound to that harness, replay missed history, and restart observation.

## How it was found

_not recorded_

## Prevention

Add reconnect and replay coverage in `agent_harness/src/domain/service/test/reattach.rs`, connection handshake tests in `agent_session/src/domain/connection/test.rs`, and native adapter coverage in `coding_agent_worker/src/herdr/acp_agent/test.rs`.

## Prior art

- [#6233](https://github.com/macro-inc/macro/pull/6233): Earlier recovery work used ACP load and transcript replay for hosted sessions.
