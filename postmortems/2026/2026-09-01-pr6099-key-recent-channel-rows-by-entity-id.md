---
pr: 6099
title: "fix(web): key recent channel rows by entity id"
date: 2026-09-01
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/sidebar/channels-recent-widget.tsx"
  - "apps/web/src/lib/queries/soup/backfill.test.tsx"
  - "apps/web/src/lib/queries/soup/backfill.ts"
severity: user-facing
source: enriched
---

# fix(web): key recent channel rows by entity id

[#6099](https://github.com/macro-inc/macro/pull/6099), merged 2026-09-01.

## Symptom

Recent channel rows could remount on a data refresh even when their entity IDs stayed the same.

## Root cause

`ChannelsRecentWidget` used Solid's `For` to identify rows by object reference.

## Fix

Key both widget variants by `channel.entity.id` and read the current object from the keyed accessor. In `queries/soup/backfill.ts`, retry cache-host readiness before starting backfill.

## How it was found

_not recorded_

## Prevention

`queries/soup/backfill.test.tsx` checks that backfill starts when the cache host becomes ready without a leadership change.

## Prior art

None found.
