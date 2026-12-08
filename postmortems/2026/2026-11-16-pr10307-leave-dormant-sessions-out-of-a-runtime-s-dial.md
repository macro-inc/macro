---
pr: 10307
title: "fix(agent-harness): leave dormant sessions out of a runtime's dial"
date: 2026-11-16
area: "agent-harness"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "agent_session"
paths:
  - ".sqlx/query-12d1535384d8af42e0ca08336303e419bb04bc63f2a58d71ad7aaf7ddbbe5154.json"
  - ".sqlx/query-f6a7b6b9697751fa8840e9e14d6288691d4f7925111d111a2d48f68549ebe5d1.json"
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/model.rs"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/domain/service/reattach.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_harness/src/domain/service/test/reattach.rs"
  - "crates/agent_harness/src/outbound/runtime_registry.rs"
  - "crates/agent_harness/src/outbound/runtime_registry/test.rs"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/model.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/outbound/runtime_sessions.rs"
  - "docs/runbooks/agent-harness-runtimes.md"
  - "infra/stacks/monitoring/monitors/harness-runtimes.ts"
  - "services/agent_harness_service/src/harness_bindings.rs"
  - "services/agent_harness_service/src/harness_bindings/test.rs"
severity: user-facing
source: enriched
---

# fix(agent-harness): leave dormant sessions out of a runtime's dial

[#10307](https://github.com/macro-inc/macro/pull/10307), merged 2026-11-16.

## Symptom

As a runtime accumulated old sessions, every reconnect classified more sessions even when most had been idle for days.

## Root cause

Reattachment limited restores but still resolved every listed session. The runtime's session list retained historical entries.

## Fix

The `sessions_on_harness` query derives dormancy from server activity and pending work. `dial_reattach` skips dormant sessions when classifying eager and lazy attachments.

## How it was found

_not recorded_

## Prevention

`crates/agent_harness/src/domain/service/test/reattach.rs` and `services/agent_harness_service/src/harness_bindings/test.rs` cover dormancy and activity guards.

## Prior art

- [#10224](https://github.com/macro-inc/macro/pull/10224): Bounded runtime restores and introduced backoff.
- [#9225](https://github.com/macro-inc/macro/pull/9225): Added native session reattachment after reconnect.
