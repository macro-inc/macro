---
pr: 2217
title: "fix(notif): mark connection live during ping"
date: 2026-03-26
area: "notif"
crates: []
paths:
  - "rust/cloud-storage/connection_gateway/src/api/connection/messages.rs"
  - "rust/cloud-storage/last_online_tracker/src/inbound.rs"
severity: user-facing
source: backfilled
---

# fix(notif): mark connection live during ping

[#2217](https://github.com/macro-inc/macro/pull/2217), merged 2026-03-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR refreshes the last online check timer during pings to connection gateway.

This prevents the last online time from going stale in long lived sockets which will prevent receiving digest notification for notification received while connected to the server

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
