---
pr: 13817
title: "fix(sidebar): drag sections to reorder again"
date: 2026-12-04
area: "sidebar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/AGENTS.md"
  - "apps/web/src/components/app/ItemDragAndDrop.tsx"
  - "apps/web/src/components/app/item-drag-sensor.test.tsx"
  - "apps/web/src/components/app/item-drag-sensor.ts"
  - "apps/web/src/components/view-shell/SectionDropIndicator.tsx"
  - "apps/web/src/features/calendar-view/browser-test/header/sidebar-reorder.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/sidebar.tsx"
severity: user-facing
source: written
---

# fix(sidebar): drag sections to reorder again

[#13817](https://github.com/macro-inc/macro/pull/13817), merged 2026-12-04.

## Symptom

Dragging a sidebar section by its heading showed the "Reordering section" card, but no line marked where it would land and the drop left the order unchanged, in every sidebar that reorders sections (reported on Calendar). The keyboard Reorder control still worked.

## Root cause

`ItemDndProvider`'s pointer collision detector reads a pointer that, since #11494, only the item drag sensor's move callback sets. Section headings start drags with their own sensor (`createDistancePointerSensor` in `SidebarSectionDragHandle`), so during a section drag the detector had no pointer, found no droppable, and `onDragEnd` delivered none.

## Fix

The collision pointer follows the sensor driving the drag: the item sensor's tracked pointer while it is active (it still clears it to cancel), otherwise the active sensor's current coordinates from the provider state.

## How it was found

A user report with a screen recording, reproduced in a browser test on the real calendar sidebar under the app's drag provider and in the Passwords sidebar harness.

## Prevention

`item-drag-sensor.test.tsx` covers a drag driven by another sensor in `ItemDndProvider`; `sidebar-reorder.browser.e2e.ts` drags real calendar sidebar sections under the app's provider (line, drop, reload, Escape, keyboard). `components/app/AGENTS.md` states that the provider hit-tests at the driving sensor's pointer.

## Prior art

- [#11494](https://github.com/macro-inc/macro/pull/11494): centralized item drag activation and cleanup in `item-drag-sensor.ts` and moved the collision pointer there, which left other sensors' drags without a target.
- [#9651](https://github.com/macro-inc/macro/pull/9651): clearing the shared collision pointer before the mouse sensor finished lost drop targets on release; the pointer's lifetime must match the sensor that completes the drag.
- [#9393](https://github.com/macro-inc/macro/pull/9393) and [#9432](https://github.com/macro-inc/macro/pull/9432): introduced Chat section reordering and the distance pointer sensor the section handle uses.
- Lesson: the provider's collision input was owned by one sensor's lifecycle twice; each change to it broke drags from the others, and no test drove a non-item sensor through `ItemDndProvider`.
