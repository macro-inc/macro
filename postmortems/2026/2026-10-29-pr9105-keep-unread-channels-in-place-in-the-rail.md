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
source: backfilled
---

# fix(channels): keep unread channels in place in the rail

[#9105](https://github.com/macro-inc/macro/pull/9105), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

The Channels and Direct messages sections of the rail sort by latest activity
(`updated_at`) and show unread only as a dot. When two channels were already
unread, a new message in the lower one moved it above the other with no visible
change, so the list looked like it was jumping around for no reason.

## Fix

In the `updated_at` sort, an unread channel's sort date is its oldest unseen
notification (or its `updatedAt`, if earlier). It holds the place it took when
it first went unread; further messages don't move it. Once read, it goes back
to sorting by latest activity. A channel going from read to unread still moves
up, because its dot appears at the same time.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/core/channel-sort.test.ts`

## Prior art

_not recorded_
