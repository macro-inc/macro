---
pr: 1809
title: "fix(soup): filter and sort bugs"
date: 2026-03-06
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/filters.ts"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/sort-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-context-filters.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-context-sort.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/sort-options.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): filter and sort bugs

[#1809](https://github.com/macro-inc/macro/pull/1809), merged 2026-03-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Removes the frecency sort option for some views
- Removes the channel visibility filter because there are no public channels at the moment
- Fixes the email attachments filter to not show ics attachments

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
