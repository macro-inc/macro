---
pr: 10536
title: "fix(local): honor tracing policy for the sync worker"
date: 2026-11-12
area: "local"
crates:
  - "sync-service"
paths:
  - "docker/docker-compose.yml"
  - "docker/sync-service.Dockerfile"
  - "docs/development/running-locally.md"
  - "services/sync-service/AGENTS.md"
  - "services/sync-service/README.md"
  - "services/sync-service/wrangler.docker.toml"
  - "tooling/xtask/crates/xtask_local/src/local/env_layer.rs"
  - "tooling/xtask/crates/xtask_local/src/local/env_layer/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose.rs"
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose/test.rs"
severity: user-facing
source: enriched
---

# fix(local): honor tracing policy for the sync worker

[#10536](https://github.com/macro-inc/macro/pull/10536), merged 2026-11-12.

## Symptom

The local sync worker could attempt trace exports with tracing disabled and delay unrelated requests.

## Root cause

The worker configured its exporter independently, and an inherited environment value could override the generated Compose setting.

## Fix

The local environment and Compose generators resolve the worker endpoint after overlays and clear it when tracing is off. The Compose and Wrangler configuration pass it explicitly, with an empty default for direct runs.

## How it was found

_not recorded_

## Prevention

The PR body records off/on environment precedence coverage in the local tooling changes.

## Prior art

None found.
