---
pr: 11672
title: "fix(search): share one Redis connection for the API-key search bucket"
date: 2026-11-20
area: "search"
crates:
  - "document_storage_service"
  - "rate_limit"
paths:
  - "crates/rate_limit/AGENTS.md"
  - "crates/rate_limit/Cargo.toml"
  - "crates/rate_limit/src/outbound/redis.rs"
  - "crates/rate_limit/src/outbound/redis/test.rs"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/Cargo.toml"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: enriched
---

# fix(search): share one Redis connection for the API-key search bucket

[#11672](https://github.com/macro-inc/macro/pull/11672), merged 2026-11-20.

## Symptom

During a burst of API-key searches, token-bucket checks slowed down and some timed out.

## Root cause

The Redis token bucket opened a new connection for each draw.

## Fix

`rate_limit/src/outbound/redis.rs` uses a shared multiplexed `ConnectionManager`. The document storage service creates the manager once for the bucket.

## How it was found

A dev load test showed a connection spike, elevated draw latency, and timeouts despite low Redis CPU.

## Prevention

`crates/rate_limit/src/outbound/redis/test.rs` updates coverage for connection-manager-backed draws.

## Prior art

- [#11620](https://github.com/macro-inc/macro/pull/11620): added the API-key search token bucket.
