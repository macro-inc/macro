---
pr: 8454
title: "fix(reviews): keep pull requests in date order after live updates"
date: 2026-10-21
area: "reviews"
crates:
  - "web"
paths:
  - "apps/web/src/features/reviews-view/reviews-filter.test.ts"
  - "apps/web/src/features/reviews-view/reviews-filter.ts"
severity: user-facing
source: backfilled
---

# fix(reviews): keep pull requests in date order after live updates

[#8454](https://github.com/macro-inc/macro/pull/8454), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

The Reviews list repeats its date headings: Today, Yesterday, Today, Yesterday, Today, Last 7 days, Today… Every misplaced row is a pull request updated in the minutes before the screenshot, sitting in the slot its *previous* `updatedAt` would occupy.

[Involves me list with repeated date headings](https://cursor.com/agents/bc-472d0b30-f616-4e6b-9967-d0f5510a9698/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Freviews-grouping-before.png)

GitHub pull requests have no sort facts in the local GraphQL cache's Soup projection (`project_soup_item` returns `None` for `ForeignEntity`). Local reconciliation therefore treats them as unknown and keeps the sort value from the fetched server page snapshot, while the row it renders is the live cache record with the new `updatedAt`. `buildReviewsRows` starts a heading whenever the bucket changes, so each out-of-place row opens a new group.

## Fix

- `applyReviewLinks` (`reviews-filter.ts`) now orders loaded rows by the timestamp the selected sort uses (`updatedAt` or `createdAt`, in either direction). The priority sort runs after it, so equal priorities are ordered by recency. The list, board, and date headings all follow current timestamps.
- Tests cover each date sort and a row updated after load.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/reviews-view/reviews-filter.test.ts`

## Prior art

_not recorded_
