---
pr: 2185
title: "fix(soup): hide disabled context menu items"
date: 2026-03-25
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-entity-actions-menu.tsx"
severity: user-facing
source: enriched
---

# fix(soup): hide disabled context menu items

[#2185](https://github.com/macro-inc/macro/pull/2185), merged 2026-03-25.

## Symptom

The unified-list right-click menu displayed unavailable actions as disabled rows.

## Root cause

`SoupEntityActionsMenu` always rendered those items and used the action predicates only for their `disabled` props.

## Fix

Wrap items in `Show` conditions based on action availability. In `soup-entity-actions-menu.tsx`, also gate separators and groups so the menu presents only the relevant actions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
