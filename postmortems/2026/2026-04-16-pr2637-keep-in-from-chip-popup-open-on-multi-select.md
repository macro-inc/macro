---
pr: 2637
title: "fix(search): keep In/From chip popup open on multi-select"
date: 2026-04-16
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/active-filter-chips.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/search-filter-controls.tsx"
  - "js/app/packages/entity/src/extractors/entity-icon.tsx"
severity: user-facing
source: backfilled
---

# fix(search): keep In/From chip popup open on multi-select

[#2637](https://github.com/macro-inc/macro/pull/2637), merged 2026-04-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

channel search in/from filters multi-select stays open. also prevents hover/click state on the user icon in the in filter. also i disable click/hover state on the channel entity icon in the in: filter so you don't accidentally click the channel when you don't want to

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
