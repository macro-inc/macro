---
pr: 11565
title: "fix(calendar): show calendar setup above the grid, not over its events"
date: 2026-11-20
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/SetupStatus.test.tsx"
  - "apps/web/src/features/calendar-view/components/SetupStatus.tsx"
  - "apps/web/src/features/calendar-view/components/Workspace.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.test.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/toasts.md"
severity: user-facing
source: backfilled
---

# fix(calendar): show calendar setup above the grid, not over its events

[#11565](https://github.com/macro-inc/macro/pull/11565), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

A user without a working calendar of their own whose grid still shows events (a teammate's out-of-office, or a calendar shared with them) got the calendar setup prompt as a floating pill pinned to the bottom right of the grid. It also rises above any open desktop toast, so it often lands mid-grid, over events in the last columns.

## Fix

- In that state the prompt is now a banner in the calendar's flow, with the same title, description and action as the empty-grid prompt. It sits above the grid on desktop and tablets, and below it on phones, where `RangeUnavailableBanner` already goes. The grid gives up the banner's height instead of being covered.
- The empty-grid overlay is unchanged, and the sync-error box no longer offsets itself to clear the pill.
- `SetupStatus` keeps the overlay and the sync errors; the new `SetupBanner` renders the banner; both read one `useCalendarSetup`.
- The tests render both where the calendar view does and check which one shows the prompt.
- Docs: the calendar and toast agent guides.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/SetupStatus.test.tsx`
- `apps/web/src/lib/core/component/Toast/ToastRegion.test.tsx`

## Prior art

_not recorded_
