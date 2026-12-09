---
pr: 3876
title: "fix(search): exclude foreign entities from search soup view"
date: 2026-06-09
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
severity: user-facing
source: enriched
---

# fix(search): exclude foreign entities from search soup view

[#3876](https://github.com/macro-inc/macro/pull/3876), merged 2026-06-09.

## Symptom

The Soup search view showed foreign-entity rows even though full-text search did not support them.

## Root cause

The search preset in `soup-filter-presets.ts` left its feed unfiltered for foreign entities.

## Fix

The preset filters on a foreign record ID that matches no records. Foreign-entity rows are excluded until they have search support.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
