---
pr: 3268
title: "fix(notif): make full collapsible row clickable to expand"
date: 2026-05-14
area: "notif"
crates: []
paths:
  - "js/app/packages/entity/src/components/CollapsibleList.tsx"
severity: user-facing
source: enriched
---

# fix(notif): make full collapsible row clickable to expand

[#3268](https://github.com/macro-inc/macro/pull/3268), merged 2026-05-14.

## Symptom

Clicking the open space on a collapsed notification group's Show More row did not expand it.

## Root cause

The button in `CollapsibleList.tsx` occupied only part of the padded row, leaving the wrapper outside its click target.

## Fix

`ToggleButton` makes the row itself the full-width button. Its context-menu handler prevents right-click from opening a menu.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
