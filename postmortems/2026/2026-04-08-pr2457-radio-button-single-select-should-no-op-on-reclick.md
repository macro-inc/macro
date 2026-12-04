---
pr: 2457
title: "fix: radio button single select should no-op on reclick"
date: 2026-04-08
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/filter-primitives.tsx"
severity: user-facing
source: enriched
---

# fix: radio button single select should no-op on reclick

[#2457](https://github.com/macro-inc/macro/pull/2457), merged 2026-04-08.

## Symptom

Clicking the selected radio option again cleared the filter.

## Root cause

`FilterSelect` in `filter-primitives.tsx` forwarded a missing selection as an empty array.

## Fix

Return early when the select callback has no selected value. Pass the selected option to `onChange` when one exists.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
