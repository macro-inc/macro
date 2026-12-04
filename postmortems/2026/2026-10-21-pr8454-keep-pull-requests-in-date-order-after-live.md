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
source: enriched
---

# fix(reviews): keep pull requests in date order after live updates

[#8454](https://github.com/macro-inc/macro/pull/8454), merged 2026-10-21.

## Symptom

Reviews showed repeated date headings after pull requests updated live.

## Root cause

The local Soup projection did not produce sort facts for foreign entities. Rows displayed the new timestamps while reconciliation retained the fetched page's old order.

## Fix

`apps/web/src/features/reviews-view/reviews-filter.ts` sorts loaded rows by the selected mode's current timestamps before grouping. Priority sorting keeps recency as the tie order.

## How it was found

A screenshot showed repeated date sections with recently updated rows sitting in their prior positions.

## Prevention

`reviews-filter.test.ts` covers resorting updated rows and preserving server order for rows that lack timestamps.

## Prior art

None found.
