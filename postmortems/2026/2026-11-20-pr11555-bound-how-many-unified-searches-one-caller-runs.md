---
pr: 11555
title: "fix(search): bound how many unified searches one caller runs at once"
date: 2026-11-20
area: "search"
crates:
  - "document_storage_service"
  - "sdk"
  - "search_service"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/lib/service-clients/service-search/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/Cargo.toml"
  - "crates/search_service/src/api/context.rs"
  - "crates/search_service/src/api/search/caller.rs"
  - "crates/search_service/src/api/search/simple.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/search_service/src/api/search/unified.rs"
  - "crates/search_service/src/domain.rs"
  - "crates/search_service/src/domain/search_lanes.rs"
  - "crates/search_service/src/domain/search_lanes/test.rs"
  - "crates/search_service/src/lib.rs"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/specs/search.json"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: enriched
---

# fix(search): bound how many unified searches one caller runs at once

[#11555](https://github.com/macro-inc/macro/pull/11555), merged 2026-11-20.

## Symptom

A burst of unified searches could build up the OpenSearch queue and delay other users' searches.

## Root cause

The unified search service did not bound how many concurrent searches a single caller could execute.

## Fix

Add caller-scoped semaphore lanes in `search_lanes` and take a permit before reads in `perform_unified_search`. Separate human sessions, agents, routines and credential kinds and return a retryable busy response when a wait expires.

## How it was found

Production telemetry showed concentrated concurrent searches, a growing search queue and slow requests during a burst.

## Prevention

Add lane and handler coverage in `crates/search_service/src/domain/search_lanes/test.rs` and `api/search/simple/simple_unified/test.rs`.

## Prior art

None found.
