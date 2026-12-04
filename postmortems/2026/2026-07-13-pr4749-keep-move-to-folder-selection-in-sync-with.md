---
pr: 4749
title: "fix(soup): keep move-to-folder selection in sync with visible items"
date: 2026-07-13
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/bulk-edit/BulkMoveToProjectView.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): keep move-to-folder selection in sync with visible items

[#4749](https://github.com/macro-inc/macro/pull/4749), merged 2026-07-13.

## Symptom

The modal tracks the highlighted row (`focusedIndex`) and the actual move target (`selectedProject`) as separate state. When the modal opens, the first folder in the list is auto-selected. Typing a search rebuilds the visible list, but the reset logic only updated the selection when `focusedIndex` was `-1` or past the end of the new list. With one search result and `focusedIndex` still `0`, neither condition hit — so the filtered folder got the highlight while `selectedProject` silently stayed on the original first folder. Pressing Enter (or clicking Move) then moved the items into that stale folder.

## Root cause

_not recorded_

## Fix

Fixes a bug in the bulk "Move to folder" modal (opened from soup) where searching for a folder and pressing Enter moved the items into the wrong folder.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
