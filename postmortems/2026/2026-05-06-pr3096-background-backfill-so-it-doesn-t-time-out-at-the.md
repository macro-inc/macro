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
source: enriched
---

# fix(sps): background backfill so it doesn't time out at the ALB

[#3096](https://github.com/macro-inc/macro/pull/3096), merged 2026-05-06.

## Symptom

Full-corpus search backfills could disconnect and stop partway through the corpus.

## Root cause

The search processing service ran the drain inline in the POST handler. It outlasted the load balancer's 60-second idle timeout, and dropping the request also dropped the drain future.

## Fix

`api/internal/backfill.rs` starts a background Tokio task and returns HTTP 202 with a job ID. The new status route reports progress, and shutdown uses cancellation tokens to stop drains between pages.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
