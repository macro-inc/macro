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
source: enriched
---

# fix(notif): mark connection live during ping

[#2217](https://github.com/macro-inc/macro/pull/2217), merged 2026-03-26.

## Symptom

A long-lived connection could have a stale last-online timestamp despite continuing to ping, affecting digest notification handling.

## Root cause

Connection lifetime guards recorded online state on creation and drop, but the ping path in `connection_gateway/src/api/connection/messages.rs` did not refresh it.

## Fix

The ping handler now records the user's online status through the last-online worker. `last_online_tracker/src/inbound.rs` adds a `record_online` method to queue that update without creating a lifetime guard.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
