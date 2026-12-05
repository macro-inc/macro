---
pr: 4445
title: "fix(tags): keep label edit/create actions in view"
date: 2026-07-02
area: "tags"
crates: []
paths:
  - "js/app/packages/property/src/tags/TagPicker.tsx"
severity: user-facing
source: enriched
---

# fix(tags): keep label edit/create actions in view

[#4445](https://github.com/macro-inc/macro/pull/4445), merged 2026-07-02.

## Symptom

Editing or creating a label at the bottom of the tag picker could clip its action buttons.

## Root cause

The expanded row changed height inside the scroll viewport, and input focus could scroll the input without revealing the entire row.

## Fix

`TagPicker.tsx` scrolls the expanded row into view on the next frame and focuses the input with `preventScroll`. The scroll container adds bottom scroll padding.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
