---
pr: 11543
title: "fix(agent_harness_service): give lease renewals their own connection"
date: 2026-11-20
area: "agent_harness_service"
crates:
  - "agent_harness_service"
paths:
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/Cargo.toml"
  - "services/agent_harness_service/src/harness_bindings.rs"
  - "services/agent_harness_service/src/harness_bindings/test.rs"
severity: user-facing
source: enriched
---

# fix(agent_harness_service): give lease renewals their own connection

[#11543](https://github.com/macro-inc/macro/pull/11543), merged 2026-11-20.

## Symptom

Live harnesses could appear offline when lease renewals queued behind database work.

## Root cause

`PgHarnessPresence` used the shared pool for renewals, whose default acquisition timeout could span the entire 30-second lease.

## Fix

Renewal uses a dedicated one-connection pool with five-second acquisition and statement bounds. If a renewal times out, it closes the connection so a stalled socket cannot occupy the only slot.

## How it was found

A SQL test reproduced the shared-pool stall, and a proxy reproduction silenced the renewal connection mid-query.

## Prevention

`services/agent_harness_service/src/harness_bindings/test.rs` covers renewal with a saturated shared pool and a stalled connection.

## Prior art

- [#11539](https://github.com/macro-inc/macro/pull/11539): Added tracing for the renewal path.
