---
pr: 12351
title: "fix(calendar): warn on the phone calendar list when sync keeps failing"
date: 2026-11-28
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/views/mobile/calendar-sidebar.test.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-sidebar.tsx"
  - "apps/web/src/features/calendar/components/SourceControls.tsx"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): warn on the phone calendar list when sync keeps failing

[#12351](https://github.com/macro-inc/macro/pull/12351), merged 2026-11-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The phone calendar drawer drew its calendar rows by hand, so it never showed the sync-failure warning that the old phone sheet showed through `CalendarSourceLabel`: a calendar whose sync kept failing looked healthy on phones and tablets. The drawer's rows now render `CalendarSourceLabel`, as the desktop sidebar does. Touch has no hover for the warning's tooltip, so a failing calendar shows the warning icon with "Sync failed: <error>" under its name, and the row grows to fit. That text is now the `calendar.syncFailed` message, with the same English, because the drawer is translated; the desktop sidebar uses the same component. The calendar agent guide again says what phones show.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/views/mobile/calendar-sidebar.test.tsx`

## Prior art

_not recorded_
