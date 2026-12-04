---
pr: 1391
title: "fix: focus split on preview entity click"
date: 2026-02-06
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
severity: user-facing
source: enriched
---

# fix: focus split on preview entity click

[#1391](https://github.com/macro-inc/macro/pull/1391), merged 2026-02-06.

## Symptom

Clicking an already previewed entity could leave browser focus outside its list row.

## Root cause

`UnifiedListView` handled the click without moving DOM focus to the entity row.

## Fix

`js/app/packages/app/component/UnifiedListView.tsx` finds the clicked target's closest entity row. If it is an `HTMLElement`, the click handler focuses it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
