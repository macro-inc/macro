---
pr: 3075
title: "fix(kommand): preserve non-search row selection across tab"
date: 2026-05-05
area: "kommand"
crates: []
paths:
  - "js/app/packages/app/component/command/CommandMenu.tsx"
severity: user-facing
source: enriched
---

# fix(kommand): preserve non-search row selection across tab

[#3075](https://github.com/macro-inc/macro/pull/3075), merged 2026-05-05.

## Symptom

In Cmd+K, moving through an empty category could leave the search row selected when the next category had selectable results.

## Root cause

In `CommandMenu.tsx`, the selection-reset effect watched the query but did not rerun on category changes, and separate handlers forced index zero.

## Fix

The effect now watches `CommandState.categoryFilter` as well as the query. Removing forced index resets lets the effect choose the first applicable row on each category change.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3041](https://github.com/macro-inc/macro/pull/3041): Changed automatic selection of the same search row.
