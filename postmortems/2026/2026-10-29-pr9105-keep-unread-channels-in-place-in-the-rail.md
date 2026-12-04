---
pr: 9105
title: "fix(channels): keep unread channels in place in the rail"
date: 2026-10-29
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/core/channel-sort.test.ts"
  - "apps/web/src/features/channels-view/core/channel-sort.ts"
  - "apps/web/src/features/channels-view/queries.ts"
severity: user-facing
source: enriched
---

# fix(channels): keep unread channels in place in the rail

[#9105](https://github.com/macro-inc/macro/pull/9105), merged 2026-10-29.

## Symptom

An already-unread channel could jump above other unread channels on each new message,
with no visible change to its unread dot.

## Root cause

The Channels rail always sorted by the latest `updated_at`, even for rows that were
already unread.

## Fix

`apps/web/src/features/channels-view/core/channel-sort.ts` uses the earlier of the
oldest unseen notification and channel activity for unread rows. Read channels keep the
usual latest-activity order.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channels-view/core/channel-sort.test.ts` covers stable unread
ordering, promotion on first unread, and sorting read rows by latest activity.

## Prior art

None found.
