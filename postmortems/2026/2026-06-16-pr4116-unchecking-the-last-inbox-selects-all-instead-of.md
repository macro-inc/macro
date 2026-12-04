---
pr: 4116
title: "fix(multi-inbox): unchecking the last inbox selects all instead of none"
date: 2026-06-16
area: "multi-inbox"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/inbox-selector.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/mobile-filter-drawer.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/search/search-facets.tsx"
severity: user-facing
source: backfilled
---

# fix(multi-inbox): unchecking the last inbox selects all instead of none

[#4116](https://github.com/macro-inc/macro/pull/4116), merged 2026-06-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Unchecking the only selected inbox produced an empty "No inboxes" view; now an empty selection collapses back to the all-inboxes default. Applied to the email view inbox selector (incl. the mobile drawer) and the search inbox facet in separate commits.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
