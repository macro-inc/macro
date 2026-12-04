---
pr: 3102
title: "fix(sps): back the backfill job registry with dynamodb"
date: 2026-05-06
area: "sps"
crates: []
paths:
  - "infra/packages/resources/src/resources/dynamodb.ts"
  - "infra/stacks/search-processing-service/index.ts"
  - "infra/stacks/search-processing-service/service.ts"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/search_processing_service/Cargo.toml"
  - "rust/cloud-storage/search_processing_service/src/api/internal/backfill.rs"
  - "rust/cloud-storage/search_processing_service/src/api/mod.rs"
  - "rust/cloud-storage/search_processing_service/src/config.rs"
  - "rust/cloud-storage/search_processing_service/src/domain/jobs.rs"
  - "rust/cloud-storage/search_processing_service/src/domain/jobs/test.rs"
  - "rust/cloud-storage/search_processing_service/src/domain/service.rs"
  - "rust/cloud-storage/search_processing_service/src/domain/service/test.rs"
  - "rust/cloud-storage/search_processing_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(sps): back the backfill job registry with dynamodb

[#3102](https://github.com/macro-inc/macro/pull/3102), merged 2026-05-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The SPS backfill registry was in-memory, which fell apart with prod's 1–10 ECS task autoscaling and no ALB stickiness — a status poll could land on a different pod than the one that handled the POST and 404. Move the registry to the connection-gateway Redis (already in the stack for DCS), one hash per job at `sps:backfill:job:{id}` with `HINCRBY` for live progress and a 24h TTL as the cleanup mechanism. Per-instance `CancellationToken`s stay in process for SIGTERM. Stale `running` entries from killed pods sweep themselves out via TTL.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
