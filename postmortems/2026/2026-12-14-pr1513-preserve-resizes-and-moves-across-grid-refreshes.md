---
pr: 1513
title: "fix(calendar): preserve resizes and moves across grid refreshes"
date: 2026-12-14
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/CalendarGrid.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarGrid.tsx"
  - "apps/web/src/features/calendar/primitives/create-grid-event-interaction.ts"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-14-pr1513-preserve-resizes-and-moves-across-grid-refreshes.md"
severity: user-facing
source: written
---

# fix(calendar): preserve resizes and moves across grid refreshes

[#1513](https://github.com/macro-inc/macro-internal/pull/1513).

## Symptom

A resize could end with a `publicId` exception before the new time was saved. A move could also miss its save or target an occurrence removed during the gesture.

## Root cause

FullCalendar remembers the instance on press. For a resize it looks up that instance when movement crosses the drag threshold, before calling `eventResizeStart`. Removing and restoring the same public ID in between gives it a new instance. The lookup then returns an empty store and the resized event lacks a definition.

The grid paused only occurrences and sessions, and only after that lookup. Other inputs could still rebuild the combined source. The save callback also used the old snapshot to decide whether the occurrence existed.

## Fix

Hold the complete event input from press through the asynchronous stop and synchronous change callbacks. Resolve the target against live data, revert and report a missing target, and release queued updates on completion or cancellation.

## How it was found

The resize exception stack led to a reproduction in the grid component and Chromium by replacing events between press and movement.

## Prevention

`CalendarGrid.test.tsx` drives both resize handles and moves across refreshes. It checks the saved range, incoming edits and deletions, release without a drag, cancellation, timeout and unmount. A second resize must still save if the first lost its mouseup when the window blurred.

## Prior art

- [#13613](https://github.com/macro-inc/macro-internal/commit/c51b1aa53a475d4430ae20c7c9d3c30c2b675d86) showed that a chip can stay mounted while its event object changes.
- [#13492](https://github.com/macro-inc/macro-internal/commit/2baa24d2de9edcc26780c215984ce30424c24112) traced the multiple sources that rebuild the event array.
- [#559](https://github.com/macro-inc/macro-internal/pull/559) exercised grid gestures by checking the saved time after a reactive update.
- [#240](https://github.com/macro-inc/macro-internal/pull/240) guarded both move and resize until a new event has a usable ID.
