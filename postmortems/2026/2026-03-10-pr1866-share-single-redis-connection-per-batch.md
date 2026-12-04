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
source: backfilled
---

# fix(connection_gateway): share single Redis connection per batch

[#1866](https://github.com/macro-inc/macro/pull/1866), merged 2026-03-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Previously, each send_message_to_entity call created its own Redis connection via get_multiplexed_async_connection(), causing ~1s connection overhead per entity under load. Now the connection is obtained once at the handler level and cloned (cheaply) into each concurrent task.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
