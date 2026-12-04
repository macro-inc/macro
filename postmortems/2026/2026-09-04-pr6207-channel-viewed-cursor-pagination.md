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
source: enriched
---

# fix channel viewed cursor pagination

[#6207](https://github.com/macro-inc/macro/pull/6207), merged 2026-09-04.

## Symptom

A channel could appear on multiple Soup cursor pages under viewed-updated sorting.

## Root cause

The channel list SQL used updated time for the cursor comparison and ordering even when the requested sort depended on viewed time.

## Fix

Join the caller's activity row and use matching sort expressions for the cursor and both ordering stages in `pg_channels_repo.rs`. Add fallbacks for channels without viewed activity.

## How it was found

_not recorded_

## Prevention

Expanded `channel_list_pagination.sql` fixtures and pagination tests in `channels/src/outbound/pg_channels_repo/tests.rs`.

## Prior art

None found.
