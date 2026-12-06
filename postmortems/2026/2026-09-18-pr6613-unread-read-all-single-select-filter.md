---
pr: 6613
title: "fix(home): unread/read/all single select filter"
date: 2026-09-18
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ListDropdowns.test.tsx"
  - "apps/web/src/components/view-shell/ListDropdowns.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/filter-menu.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(home): unread/read/all single select filter

[#6613](https://github.com/macro-inc/macro/pull/6613), merged 2026-09-18.

## Symptom

The Home read-state filter exposed multiple selection for the mutually exclusive All, Unread and Read choices.

## Root cause

The filter dropdown always used its multi-option menu path and did not pass a group selection mode to `FilterSubmenu`.

## Fix

Pass `selectionMode` through `ListDropdowns.tsx` and render the single-selection branch in `filter-menu.tsx`. Use that branch for Home's read-state choices.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
