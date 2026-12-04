---
pr: 11673
title: "fix(calendar): fit the Replace dialog and show its time like the card"
date: 2026-11-20
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts"
  - "apps/web/src/features/calendar/components/EventReplacementDialog.test.tsx"
  - "apps/web/src/features/calendar/components/EventReplacementDialog.tsx"
  - "apps/web/src/features/calendar/utils/event-schedule.ts"
  - "apps/web/src/features/calendar/views/event-replacement.tsx"
  - "apps/web/src/features/email-compose/browser-test/calendar-replacement-fixture.tsx"
severity: user-facing
source: backfilled
---

# fix(calendar): fit the Replace dialog and show its time like the card

[#11673](https://github.com/macro-inc/macro/pull/11673), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Replace Outlook event dialog's frame kept the dialog default's 800px width while its panel stopped at 32rem, leaving an empty band to the panel's right; the frame now takes the 32rem width and the panel fills it, as the other panel dialogs do (phones keep the default drawer width). The preview also wrote its time with `toLocaleString` ("1/4/2030, 10:00:00 AM – …"); it now uses the event card's `formatEventSchedule` with the viewer's 12/24-hour setting, e.g. "Fri, January 4 · 10:00 AM–11:00 AM".

| Desktop | Phone |
| --- | --- |
|  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts`
- `apps/web/src/features/calendar/components/EventReplacementDialog.test.tsx`
- `apps/web/src/features/email-compose/browser-test/calendar-replacement-fixture.tsx`

## Prior art

_not recorded_
