---
pr: 8780
title: "fix(settings): make account settings provider-neutral for Outlook"
date: 2026-10-25
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/tour.ts"
  - "apps/web/src/features/calendar/calendar-settings.test.tsx"
  - "apps/web/src/features/calendar/calendar-settings.tsx"
  - "apps/web/src/features/calendar/components/connected-calendars.tsx"
  - "apps/web/src/features/settings/Email.tsx"
  - "apps/web/src/features/settings/core/initial-sync.test.ts"
  - "apps/web/src/features/settings/core/initial-sync.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(settings): make account settings provider-neutral for Outlook

[#8780](https://github.com/macro-inc/macro/pull/8780), merged 2026-10-25.

## Symptom

_not recorded_

## Root cause

Outlook users hit Gmail-only behavior in settings.

- Settings → Email never showed "Initial sync complete" for an Outlook inbox. The row waited for a completed backfill job, and Outlook imports through its sync streams without one.
- In Settings → Calendar, Connect calendar opened the provider picker and started a new connection, instead of asking the account it sits on to grant calendar access again.
- A primary calendar read "CalendarPrimary".
- The calendar tour told users to connect Google accounts.

## Fix

`isInitialSyncComplete` in `features/settings/core` owns the rule. Every inbox must be up to date. The server derives Outlook's sync status from its sync streams, so up to date means the import finished. Gmail also reads up to date when it has no backfill job, so Gmail still needs its latest job complete.

Connect calendar now passes the clicked account to `useAddInboxFlow` with its provider, link id, address and `calendarConsentScopes`. These are the options Settings → Email's Enable calendar already sends. Connect account still opens the picker.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/calendar-settings.test.tsx`
- `apps/web/src/features/settings/core/initial-sync.test.ts`

## Prior art

_not recorded_
