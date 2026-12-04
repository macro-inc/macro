---
pr: 2951
title: "fix(search): make sort dropdown opaque"
date: 2026-04-29
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/sort-dropdown.tsx"
severity: user-facing
source: backfilled
---

# fix(search): make sort dropdown opaque

[#2951](https://github.com/macro-inc/macro/pull/2951), merged 2026-04-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Sort dropdown was still using `bg-surface-0` (translucent) — switched to `bg-menu` to match the filter chip dropdowns updated in #2932.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
