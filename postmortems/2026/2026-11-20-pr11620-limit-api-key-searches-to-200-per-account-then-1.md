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
source: backfilled
---

# fix(search): limit API-key searches to 200 per account, then 1 a second

[#11620](https://github.com/macro-inc/macro/pull/11620), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

A user API key could send unified searches at any rate. The per-caller lanes bound how many searches run at once in each process, so a program searching in a steady loop, one search at a time, was never slowed, and every search it sent took OpenSearch search threads from everyone else. This is a safety net for a runaway loop or a new integration, not a change for any current caller.

The numbers come from 7 days of production traces measured before building. Today's busiest API keys search in short batches well above their average rate, so a fixed 60-per-minute window would have refused part of their batches every day. A bucket of 200 refilled once a second refuses a key only after it sends more than 260 in a minute, 800 in ten minutes or 3,800 in an hour, which no current key approaches, while a loop that never pauses settles at 60 a minute after its first 200.

## Fix

All of one account's user API keys share one token bucket in Redis: up to 200 searches at once, one more each second. Every process reads the same bucket, so the limit holds across replicas, which per-process lanes cannot do.

```
POST /dss/search (user API key)
  request checks ── 400s fail here, no token spent
  take a token from rtb:<hash(account)>   (Lua on Redis time, ≤ 500 ms)
     ├─ taken       → lane turn → search
     ├─ empty       → 429, Retry-After: whole seconds, no lane wait
     └─ error/timeout → lane turn → search (fail open, warn log)
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
