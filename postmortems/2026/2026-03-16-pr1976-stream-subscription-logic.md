---
pr: 1976
title: "fix(stream): stream subscription logic"
date: 2026-03-16
area: "stream"
crates: []
paths:
  - "rust/cloud-storage/connection_gateway/src/service/tracker.rs"
  - "rust/cloud-storage/stream/src/domain/traits.rs"
  - "rust/cloud-storage/stream/src/outbound/redis_pg/manager.rs"
  - "rust/cloud-storage/stream/src/outbound/redis_pg/test/manager.rs"
severity: user-facing
source: enriched
---

# fix(stream): stream subscription logic

[#1976](https://github.com/macro-inc/macro/pull/1976), merged 2026-03-16.

## Symptom

A connection tracking multiple entities could lose a stream subscription or cancel the
wrong one when it stopped tracking an entity.

## Root cause

`RedisPostgresStreamManager` indexed cancellation senders only by connection ID, so
subscriptions for different entities shared one map entry.

## Fix

`rust/cloud-storage/stream/src/outbound/redis_pg/manager.rs` indexes subscriptions by
sender ID and entity ID. The `StreamManager` trait and
`rust/cloud-storage/connection_gateway/src/service/tracker.rs` pass both IDs on
unsubscribe.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/stream/src/outbound/redis_pg/test/manager.rs` supplies entity IDs in
`test_unsub_during_stream`, `test_unsub_no_items_after`, and `test_connection_closed`.

## Prior art

- [#1542](https://github.com/macro-inc/macro/pull/1542): Also changes stream subscription close behavior in the manager and gateway.
