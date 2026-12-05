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
source: enriched
---

# fix(agent-harness): route commands through Redis

[#6195](https://github.com/macro-inc/macro/pull/6195), merged 2026-09-04.

## Symptom

_not recorded_

## Root cause

Agent harness commands depended on direct HTTP forwarding to discovered replica addresses, and harness socket ownership needed coordination across replicas.

## Fix

The harness routes commands through signed Redis Pub/Sub to an explicit replica or harness. It preserves session ownership in Postgres, uses an expiring claim for overlapping sockets, and reports unavailable targets or remote execution errors to the caller.

## How it was found

Two isolated replicas on shared Redis verified that the targeted peer executed once and the origin did not execute.

## Prevention

 `agent_harness/src/domain/service/test.rs` adds coverage for disconnected harness error classification.

## Prior art

None found.
