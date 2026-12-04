---
pr: 6195
title: "fix(agent-harness): route commands through Redis"
date: 2026-09-04
area: "agent-harness"
crates:
  - "agent_harness"
  - "agent_harness_service"
paths:
  - "Cargo.lock"
  - "crates/agent_harness/Cargo.toml"
  - "crates/agent_harness/src/domain/error.rs"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/domain/service.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_harness/src/inbound/forward.rs"
  - "crates/agent_harness/src/inbound/mod.rs"
  - "crates/agent_harness/src/outbound/forward.rs"
  - "crates/agent_harness/src/outbound/runtime_registry.rs"
  - "docker/docker-compose.yml"
  - "infra/stacks/agent-harness-service/Pulumi.dev.yaml"
  - "infra/stacks/agent-harness-service/Pulumi.prod.yaml"
  - "infra/stacks/agent-harness-service/agent_harness_service.ts"
  - "infra/stacks/agent-harness-service/index.ts"
  - "services/agent_harness_service/Cargo.toml"
  - "services/agent_harness_service/src/api.rs"
  - "services/agent_harness_service/src/api/test.rs"
  - "services/agent_harness_service/src/config.rs"
  - "services/agent_harness_service/src/main.rs"
  - "services/agent_harness_service/src/runtime_commands.rs"
  - "services/agent_harness_service/src/runtime_commands/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent-harness): route commands through Redis

[#6195](https://github.com/macro-inc/macro/pull/6195), merged 2026-09-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- route commands to an explicit replica UUID or registered harness through signed, namespaced Redis Pub/Sub
- preserve Postgres session ownership and arbitrate overlapping external harness sockets with an expiring Redis SET NX claim
- remove direct replica HTTP forwarding, ECS address discovery, and the internal forwarding route
- inject the shared macro cache as REDIS_URI and use a non-overlapping protocol-cutover deployment

## How it was found

_not recorded_

## Prevention

- cargo test -p agent_harness (145 passed)
- cargo test -p agent_harness_service (10 passed across both binaries)
- SQLX_OFFLINE=true cargo clippy -p agent_harness_service --all-targets -- -D warnings
- infra: bun run check; bun run lint
- two isolated Linux containers on shared Redis: origin received Completed with 0 local executions; explicitly targeted peer executed exactly once

Redis Pub/Sub remains intentionally at-most-once for this temporary routing layer. The domain does not retry a failed forward locally, avoiding duplicate non-idempotent execution after response loss.

## Prior art

_not recorded_
