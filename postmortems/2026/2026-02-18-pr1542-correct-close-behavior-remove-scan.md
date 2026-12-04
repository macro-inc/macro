---
pr: 1542
title: "fix(stream): correct close behavior + remove scan"
date: 2026-02-18
area: "stream"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/connection_gateway/src/main.rs"
  - "rust/cloud-storage/document_cognition_service/src/api/stream/chat_message.rs"
  - "rust/cloud-storage/document_cognition_service/src/api/stream/simple_completion.rs"
  - "rust/cloud-storage/document_cognition_service/src/main.rs"
  - "rust/cloud-storage/justfile"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-190e13cd096c3c62e7b961892744ac0c1869938293f683c2d4c82f5b92fbd4ce.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-73765c8127d3e56106f1549372dc7da6ba15584e762a9f609af8f48705a86f5c.json"
  - "rust/cloud-storage/macro_db_client/migrations/20260217194926_active_streams.sql"
  - "rust/cloud-storage/stream/Cargo.toml"
  - "rust/cloud-storage/stream/src/bin/stream_stdin.rs"
  - "rust/cloud-storage/stream/src/domain/ext.rs"
  - "rust/cloud-storage/stream/src/domain/traits.rs"
  - "rust/cloud-storage/stream/src/outbound/mod.rs"
  - "rust/cloud-storage/stream/src/outbound/redis_pg/ext.rs"
  - "rust/cloud-storage/stream/src/outbound/redis_pg/manager.rs"
  - "rust/cloud-storage/stream/src/outbound/redis_pg/mod.rs"
  - "rust/cloud-storage/stream/src/outbound/redis_pg/queries/mod.rs"
  - "rust/cloud-storage/stream/src/outbound/redis_pg/queries/test.rs"
  - "rust/cloud-storage/stream/src/outbound/redis_pg/repo.rs"
  - "rust/cloud-storage/stream/src/outbound/redis_pg/test/manager.rs"
  - "rust/cloud-storage/stream/src/outbound/redis_pg/test/mod.rs"
  - "rust/cloud-storage/stream/src/outbound/redis_pg/test/repo.rs"
  - "rust/cloud-storage/stream/src/outbound/redis_pg/test/util.rs"
severity: user-facing
source: enriched
---

# fix(stream): correct close behavior + remove scan

[#1542](https://github.com/macro-inc/macro/pull/1542), merged 2026-02-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Switch the gateway and cognition service from the Redis-only stream adapter to `RedisPostgresStreamRepo` and `RedisPostgresStreamManager`, and add the `active_streams` migration. Add an optional close delay to stream consumption in `stream/src/domain/`.

## How it was found

_not recorded_

## Prevention

Change Redis/Postgres stream manager and repository tests in `stream/src/outbound/redis_pg/test/` and add query tests in `stream/src/outbound/redis_pg/queries/test.rs`.

## Prior art

None found.
