---
pr: 3078
title: "fix(ai): stream logging"
date: 2026-05-05
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/stream/src/outbound/redis_pg/manager.rs"
severity: user-facing
source: backfilled
---

# fix(ai): stream logging

[#3078](https://github.com/macro-inc/macro/pull/3078), merged 2026-05-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Add TTL expiration detection in `stream_from_beginning` — checks if the Redis key still exists after an empty XREAD and logs + breaks instead of spinning forever
- Add logging for broadcast channel errors in the stream subscription manager, which previously broke silently
- Existing `failed to read from stream` error logging is unchanged

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
