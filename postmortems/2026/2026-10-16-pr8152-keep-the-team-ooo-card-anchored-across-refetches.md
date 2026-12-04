---
pr: 8152
title: "fix(calendar): keep the team OOO card anchored across refetches"
date: 2026-10-16
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
severity: user-facing
source: backfilled
---

# fix(calendar): keep the team OOO card anchored across refetches

[#8152](https://github.com/macro-inc/macro/pull/8152), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Opening a teammate's out-of-office from the sidebar anchors the event card to that row, and every refetch of the upcoming OOO query (the 30 s poll, and the in-place refreshes from #8150) handed `<For>` a fresh array, so it replaced every row, detached the anchor, and the card jumped to the calendar's top-left corner. The rows are now keyed by occurrence id, so refetches update them in place and the card stays put. The grid re-anchors to its own chip when it renders one, so this matters whenever the team overlay is unchecked (#8149) and the sidebar row stays the anchor.

Proof (tailnet-only, real dev data): http://gab-dev.tail90e751.ts.net:8750/ — `main` jumping on the poll vs this branch holding position, plus the #8150 payload matrix on the combined build.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx`

## Prior art

_not recorded_
