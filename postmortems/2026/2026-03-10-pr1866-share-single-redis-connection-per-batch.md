---
pr: 1866
title: "fix(connection_gateway): share single Redis connection per batch"
date: 2026-03-10
area: "connection_gateway"
crates: []
paths:
  - "rust/cloud-storage/connection_gateway/src/api/message/mod.rs"
  - "rust/cloud-storage/connection_gateway/src/service/sender.rs"
  - "rust/cloud-storage/connection_gateway/src/service/tracker.rs"
severity: user-facing
source: enriched
---

# fix(connection_gateway): share single Redis connection per batch

[#1866](https://github.com/macro-inc/macro/pull/1866), merged 2026-03-10.

## Symptom

Under load, connection gateway sends incurred roughly one second of connection overhead per entity.

## Root cause

Each call to `send_message_to_entity` in `connection_gateway/src/service/sender.rs` opened its own multiplexed Redis connection.

## Fix

Acquire Redis connections in the handlers in `api/message/mod.rs` and pass them into the sender. Batch handlers clone one multiplexed connection handle across their concurrent tasks.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
