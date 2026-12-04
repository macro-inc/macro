---
pr: 6207
title: "fix channel viewed cursor pagination"
date: 2026-09-04
area: "unknown"
crates:
  - "channels"
paths:
  - "crates/channels/fixtures/channel_list_pagination.sql"
  - "crates/channels/src/outbound/pg_channels_repo.rs"
  - "crates/channels/src/outbound/pg_channels_repo/tests.rs"
severity: user-facing
source: backfilled
---

# fix channel viewed cursor pagination

[#6207](https://github.com/macro-inc/macro/pull/6207), merged 2026-09-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes an issue with soup channel pagination which could incorrectly surface the same value on multiple cursor pages when sorting by viewed_updated.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/channels/src/outbound/pg_channels_repo/tests.rs`

## Prior art

_not recorded_
