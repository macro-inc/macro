---
pr: 6180
title: "fix(channels): delete channel endpoint broken"
date: 2026-09-03
area: "channels"
crates:
  - "channels"
  - "macro_db_client"
paths:
  - "crates/channels/src/outbound/pg_channels_repo/tests.rs"
  - "crates/macro_db_client/migrations/20260903174515_cascade_contacts_backfill_outbox_on_channel_delete.sql"
severity: user-facing
source: backfilled
---

# fix(channels): delete channel endpoint broken

[#6180](https://github.com/macro-inc/macro/pull/6180), merged 2026-09-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/channels/src/outbound/pg_channels_repo/tests.rs`

## Prior art

_not recorded_
