---
pr: 5286
title: "fix: draggable call widget cancellation"
date: 2026-07-29
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/Layout.tsx"
severity: user-facing
source: enriched
---

# fix: draggable call widget cancellation

[#5286](https://github.com/macro-inc/macro/pull/5286), merged 2026-07-29.

## Symptom

The floating call widget could remain in drag mode after an interrupted touch gesture or after it was hidden.

## Root cause

`DraggableCallWidget` only tore down its window move listener on `pointerup`, which does not arrive for cancelled pointers.

## Fix

`Layout.tsx` records a stop function for the active drag and invokes it on pointer cancellation, hiding, and cleanup. Drag start requires the primary pointer.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
