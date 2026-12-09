---
pr: 3355
title: "fix(soup): group by header label not reactive"
date: 2026-05-18
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/queries/soup/items.ts"
severity: user-facing
source: enriched
---

# fix(soup): group by header label not reactive

[#3355](https://github.com/macro-inc/macro/pull/3355), merged 2026-05-18.

## Symptom

An assignee group header in Soup could retain a stale label after the grouping changed.

## Root cause

`DefaultGroupHeader` in `soup-view.tsx` computed the group type and parsed assignee ID once instead of tracking changes to the field and group key.

## Fix

`DefaultGroupHeader` derives the ID with a memo and renders `AssigneeGroupContent` with the current ID. The child renders the user icon and display name with fallbacks, and `queries/soup/items.ts` renames the default comparator.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
