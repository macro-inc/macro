---
pr: 4761
title: "fix(search): target the clicked channel search hit, not the channel's notification"
date: 2026-07-13
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/types/entity.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.ts"
severity: user-facing
source: enriched
---

# fix(search): target the clicked channel search hit, not the channel's notification

[#4761](https://github.com/macro-inc/macro/pull/4761), merged 2026-07-13.

## Symptom

Clicking a channel search result could navigate to a notification's message instead of the clicked message.

## Root cause

Search rows received the channel-wide notifications accessor. `getChannelEntityTarget` let an attached notification override the search target.

## Fix

The search mapper stamps the matched message and optional thread in a `ChannelEntityTarget`. The resolver uses that target when present and falls back to the driving notification for container rows.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/utils.test.ts` checks that a stamped search-hit target wins over attached notifications.

## Prior art

None found.
