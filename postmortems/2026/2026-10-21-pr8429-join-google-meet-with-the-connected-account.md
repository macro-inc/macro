---
pr: 8429
title: "fix(calendar): join Google Meet with the connected account"
date: 2026-10-21
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/components/CalendarSearch.tsx"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/calendar/utils/conference-link.test.ts"
  - "apps/web/src/features/calendar/utils/conference-link.ts"
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts"
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): join Google Meet with the connected account

[#8429](https://github.com/macro-inc/macro/pull/8429), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

Joining a work-calendar Google Meet from Macro can open the user's personal Google account. Macro opens the stored meeting URL without the account hint Google Calendar adds when joining.

## Fix

- Add `authuser=<connected-calendar-email>` to Google Meet join actions in event details, the upcoming-events sidebar, and calendar search when the displayed occurrence's account is known. Email hints avoid relying on a browser-specific Google account index.
- Preserve existing parameters, including `hs`, and keep stored/copied links and other conference providers unchanged.
- Cover account selection, stale hints, parameter preservation, and non-Google URLs with regressions; document the behavior in the calendar guide.

For a work calendar, `https://meet.google.com/abc-defg-hij` now opens as `https://meet.google.com/abc-defg-hij?authuser=work%40macro.com`. Copy call link still returns the original URL.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/utils/conference-link.test.ts`
- `apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts`

## Prior art

_not recorded_
