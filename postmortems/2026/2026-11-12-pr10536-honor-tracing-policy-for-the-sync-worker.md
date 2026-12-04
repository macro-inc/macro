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
source: backfilled
---

# fix(local): honor tracing policy for the sync worker

[#10536](https://github.com/macro-inc/macro/pull/10536), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

The local sync worker configured its exporter independently of the run's tracing setting. With tracing disabled, it could still attempt exports to an unavailable collector and delay unrelated requests.

## Fix

- Resolve the worker HTTP endpoint after environment overlays and clear it when tracing is disabled.
- Prevent an inherited shell value from overriding the generated Compose setting.
- Pass the endpoint explicitly to Wrangler and default direct local runs to an empty endpoint.
- Cover off/on configuration precedence and document the local tracing policy.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
