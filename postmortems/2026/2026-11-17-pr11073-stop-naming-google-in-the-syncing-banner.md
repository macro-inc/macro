---
pr: 11073
title: "fix(calendar): stop naming Google in the syncing banner"
date: 2026-11-17
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/SyncStatus.test.tsx"
  - "apps/web/src/features/calendar-view/components/SyncStatus.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): stop naming Google in the syncing banner

[#11073](https://github.com/macro-inc/macro/pull/11073), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

The calendar's `Syncing your calendar…` banner always said events were being imported from Google, so a user whose only account is on Outlook was told the wrong provider while their first import ran. Nothing in it said the import can take a while either. An Outlook first import reads a window from a year back to two years ahead one event at a time, on a worker shared by every Outlook calendar, so it can take hours, and the current month can stay empty while events on other dates arrive. An empty grid under a banner that names the wrong provider reads as a glitch, and turning the calendar off and on again (which deletes Macro's copy and starts the import over) looks like the fix.

## Fix

- `SyncStatus.tsx`: replace the copy.
- `SyncStatus.test.tsx`: the banner shows the copy while syncing, never mentions turning the calendar off, and leaves when sync finishes.
- `docs/agent-guide/calendar.md`: describe the banner and why it names no provider and shows no progress.

The calendar view's banners are untranslated English, so the new copy stays untranslated, matching the surface.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/SyncStatus.test.tsx`

## Prior art

_not recorded_
