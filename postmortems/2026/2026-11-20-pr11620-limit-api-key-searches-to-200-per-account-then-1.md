---
pr: 11620
title: "fix(search): limit API-key searches to 200 per account, then 1 a second"
date: 2026-11-20
area: "search"
crates:
  - "document_storage_service"
  - "rate_limit"
  - "sdk"
  - "search_service"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "crates/rate_limit/AGENTS.md"
  - "crates/rate_limit/src/domain/models.rs"
  - "crates/rate_limit/src/domain/ports.rs"
  - "crates/rate_limit/src/lib.rs"
  - "crates/rate_limit/src/outbound/redis.rs"
  - "crates/rate_limit/src/outbound/redis/test.rs"
  - "crates/rate_limit/src/outbound/redis/token_bucket.lua"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/Cargo.toml"
  - "crates/search_service/src/api/context.rs"
  - "crates/search_service/src/api/search/caller.rs"
  - "crates/search_service/src/api/search/simple.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/search_service/src/api/search/unified.rs"
  - "crates/search_service/src/domain.rs"
  - "crates/search_service/src/domain/search_allowance.rs"
  - "crates/search_service/src/domain/search_allowance/test.rs"
  - "crates/search_service/src/lib.rs"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/specs/search.json"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: enriched
---

# fix(search): limit API-key searches to 200 per account, then 1 a second

[#11620](https://github.com/macro-inc/macro/pull/11620), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

The unified-search concurrency lanes limited in-flight work per process but did not bound a steady stream of sequential API-key requests per account.

## Fix

The search service uses a Redis token bucket for API-key unified search. It allows a burst of 200 and refills one token per second, returning the typed limit response when exhausted.

## How it was found

Production traces were analyzed to size the burst allowance for observed API-key usage.

## Prevention

`crates/rate_limit/src/outbound/redis/test.rs` and `crates/search_service/src/domain/search_allowance/test.rs` cover the bucket and account allowance.

## Prior art

- [#11555](https://github.com/macro-inc/macro/pull/11555): bounded per-caller concurrent search work, which this rate limit complements.
