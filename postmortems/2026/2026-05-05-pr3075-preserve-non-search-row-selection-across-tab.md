---
pr: 3075
title: "fix(kommand): preserve non-search row selection across tab"
date: 2026-05-05
area: "kommand"
crates: []
paths:
  - "js/app/packages/app/component/command/CommandMenu.tsx"
severity: user-facing
source: backfilled
---

# fix(kommand): preserve non-search row selection across tab

[#3075](https://github.com/macro-inc/macro/pull/3075), merged 2026-05-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When tabbing through Cmd+K categories, the search row was sticking as the selected item after passing through a tab with no other results. Made the selection-reset effect depend on `categoryFilter` too, so each tab switch re-checks whether to skip past the search row.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
