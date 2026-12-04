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
source: enriched
---

# fix(sps): back the backfill job registry with dynamodb

[#3102](https://github.com/macro-inc/macro/pull/3102), merged 2026-05-06.

## Symptom

Search backfill status polls could get a 404 when they reached a different service instance from the one that started the job.

## Root cause

The search processing service stored the job registry in process, while requests could be distributed across tasks.

## Fix

The stack provisions a DynamoDB table with an `expires_at` TTL. The status route in `search_processing_service/src/api/internal/backfill.rs` reads the shared registry, while shutdown cancels locally owned jobs.

## How it was found

_not recorded_

## Prevention

`search_processing_service/src/domain/jobs/test.rs` adds job-registry tests, and `src/domain/service/test.rs` updates the service fixtures.

## Prior art

 [#3096](https://github.com/macro-inc/macro/pull/3096): Introduced background backfills and the separate job-status poll.
