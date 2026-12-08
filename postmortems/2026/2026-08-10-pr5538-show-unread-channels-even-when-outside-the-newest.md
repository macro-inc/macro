---
pr: 5538
title: "fix(sidebar): show unread channels even when outside the newest 100"
date: 2026-08-10
area: "sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/sidebar/channels-recent-widget.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): show unread channels even when outside the newest 100

[#5538](https://github.com/macro-inc/macro/pull/5538), merged 2026-08-10.

## Symptom

Unread channels older than the sidebar's most recent 100 channels could be missing from the widget.

## Root cause

The recent channels widget only rendered channels present in its bounded main query.

## Fix

Derive a sorted list of unread IDs missing from the main query in `channels-recent-widget.tsx`. Fetch those channels by ID and merge only rows that are still missing and unread, deduplicating main-query results.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
