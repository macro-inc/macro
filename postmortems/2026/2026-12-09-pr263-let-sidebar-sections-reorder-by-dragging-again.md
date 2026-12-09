---
pr: 263
title: "fix(sidebar): let sidebar sections reorder by dragging again"
date: 2026-12-09
area: "sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/AGENTS.md"
  - "apps/web/src/components/app/ItemDragAndDrop.tsx"
  - "apps/web/src/components/app/item-drag-sensor.test.tsx"
  - "apps/web/src/components/app/item-drag-sensor.ts"
  - "apps/web/src/components/drag-drop/create-distance-pointer-sensor.test.ts"
  - "apps/web/src/components/drag-drop/create-distance-pointer-sensor.ts"
  - "apps/web/src/components/gantt/gantt-group-drag.test.ts"
  - "postmortems/2026/2026-12-09-pr263-let-sidebar-sections-reorder-by-dragging-again.md"
severity: user-facing
source: written
---

# fix(sidebar): let sidebar sections reorder by dragging again

[#263](https://github.com/macro-inc/macro-internal/pull/263).

## Symptom

Dragging a sidebar section header showed no drop indicator, and releasing it
left the order unchanged. Chat's section reorder, which uses the same handle,
failed the same way.

## Root cause

macro-inc/macro#11494 moved `ItemDndProvider`'s pointer tracking from global
listeners into `item-drag-sensor.ts`, which records the pointer only during
item drags. Section headers drag with the distance pointer sensor, so the
provider's collision detector had no pointer position during a section drag
and never found a drop target. The saved order in localStorage was never at
fault; nothing reached it.

## Fix

`ItemDragAndDrop.tsx` takes the pointer from the item sensor during item drags
and from the active sensor's last `sensorMove` position for every other
sensor; `item-drag-sensor.ts` exposes `isActive`. Since section drags land
again, `create-distance-pointer-sensor.ts` now ends a drag only on a
primary-button release, drops on the target under the release position
rather than the last move, and cancels when the mouse moves with no button
held (a release over an iframe or outside the window).

## How it was found

Sections could no longer be reordered by dragging. `git log -S` on the section
code found the original feature (macro-inc/macro#11393), unchanged since, and
the provider's history led to macro-inc/macro#11494.

## Prevention

`item-drag-sensor.test.tsx` renders the real section components inside
`ItemDndProvider`, drags one section below another, and checks the new order
and the saved localStorage value; it failed before the fix.
`create-distance-pointer-sensor.test.ts` covers non-primary releases,
buttonless moves, and recomputing the target at the release. `apps/web/src/components/app/AGENTS.md` now says sensors
other than the item sensor must report the pointer through `sensorMove`.

## Prior art

- macro-inc/macro#11494 (`postmortems/2026/2026-11-25-pr11494-accept-item-drops-and-clear-drag-previews.md`):
  the change that centralised pointer tracking in the item sensor and caused
  this regression; provider-wide state should not depend on one sensor.
- macro-inc/macro#9651 (`postmortems/2026/2026-11-05-pr9651-preserve-favorite-drop-targets-on-release.md`):
  drop targets in `ItemDragAndDrop.tsx` hinge on the retained pointer
  coordinates; losing them silently discards the drop.
- Pattern: both bugs lost the pointer position the collision detector needs,
  so no drop target was found and the drop did nothing.
