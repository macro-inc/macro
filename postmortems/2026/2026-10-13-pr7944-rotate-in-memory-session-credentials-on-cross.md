---
pr: 7944
title: "fix(agents): rotate in-memory session credentials on cross-replica resume"
date: 2026-10-13
area: "agents"
crates:
  - "agent_harness_service"
  - "agent_inmem"
paths:
  - "Cargo.lock"
  - "crates/agent_inmem/src/outbound/manager.rs"
  - "crates/agent_inmem/src/outbound/manager/test.rs"
  - "services/agent_harness_service/Cargo.toml"
  - "services/agent_harness_service/src/containers.rs"
  - "services/agent_harness_service/src/containers/test.rs"
severity: user-facing
source: enriched
---

# fix(agents): rotate in-memory session credentials on cross-replica resume

[#7944](https://github.com/macro-inc/macro/pull/7944), merged 2026-10-13.

## Symptom

After the harness restarted, messages to a resumed in-memory agent session could repeatedly fail with `Session MCP credential is missing`.

## Root cause

The original replica held the raw egress token in `InMemAgentManager::tokens`. Another replica could recover the session row but had only the persisted hash and attached without MCP servers.

## Fix

The harness rotates the missing session credential on cross-replica recovery and attaches the resumed runtime with the replacement. The manager releases pooled MCP sessions tied to the invalidated token.

## How it was found

_not recorded_

## Prevention

`agent_inmem/src/outbound/manager/test.rs` covers pooled sessions across credential changes, and `agent_harness_service/src/containers/test.rs` adds recovery coverage.

## Prior art

None found.
