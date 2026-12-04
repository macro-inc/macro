---
pr: 3096
title: "fix(sps): background backfill so it doesn't time out at the ALB"
date: 2026-05-06
area: "sps"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/search_processing_service/Cargo.toml"
  - "rust/cloud-storage/search_processing_service/src/api/context.rs"
  - "rust/cloud-storage/search_processing_service/src/api/internal/backfill.rs"
  - "rust/cloud-storage/search_processing_service/src/api/mod.rs"
  - "rust/cloud-storage/search_processing_service/src/domain/jobs.rs"
  - "rust/cloud-storage/search_processing_service/src/domain/mod.rs"
  - "rust/cloud-storage/search_processing_service/src/domain/service.rs"
  - "rust/cloud-storage/search_processing_service/src/domain/service/test.rs"
  - "rust/cloud-storage/search_processing_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(sps): background backfill so it doesn't time out at the ALB

[#3096](https://github.com/macro-inc/macro/pull/3096), merged 2026-05-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Full-corpus SPS backfills run inline in the request handler and take minutes — well past the 60s ALB idle timeout — so the connection drops, axum drops the future, and the orchestrator dies mid-corpus. Each POST `/internal/backfill/*` now spawns the drain onto a tokio task and returns `202 Accepted` with a job id; clients poll `GET /internal/backfill/{job_id}` for progress, and a graceful shutdown signal fires every tracked `CancellationToken` so drains stop between pages instead of being killed mid-publish.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
