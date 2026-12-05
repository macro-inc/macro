---
pr: 3078
title: "fix(ai): stream logging"
date: 2026-05-05
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/stream/src/outbound/redis_pg/manager.rs"
severity: user-facing
source: enriched
---

# fix(ai): stream logging

[#3078](https://github.com/macro-inc/macro/pull/3078), merged 2026-05-05.

## Symptom

A stream subscription could terminate without an explanation in logs.

## Root cause

`RedisPostgresStreamManager` discarded the broadcast notification receive error before
breaking the subscription loop.

## Fix

`rust/cloud-storage/stream/src/outbound/redis_pg/manager.rs` logs the error and entity
ID before ending the subscription. The termination now has a diagnostic warning.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1542](https://github.com/macro-inc/macro/pull/1542): Also changes stream subscription termination behavior.
