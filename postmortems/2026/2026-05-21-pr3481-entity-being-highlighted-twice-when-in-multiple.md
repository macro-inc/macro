---
pr: 3481
title: "fix(soup): Entity being highlighted twice when in multiple groups"
date: 2026-05-21
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/create-soup-state.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): Entity being highlighted twice when in multiple groups

[#3481](https://github.com/macro-inc/macro/pull/3481), merged 2026-05-21.

## Symptom

An entity appearing in multiple groups could have two rows highlighted at once.

## Root cause

`createSoupState` keyed focus by entity ID, which could be shared by multiple visible rows.

## Fix

`create-soup-state.ts` tracks the focused row by index and remembers its ID across row updates. `soup-view.tsx` passes row indexes when it can identify the exact row.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
