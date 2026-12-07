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
source: enriched
---

# fix(calendar): fit the Replace dialog and show its time like the card

[#11673](https://github.com/macro-inc/macro/pull/11673), merged 2026-11-20.

## Symptom

The Outlook event replacement dialog had an empty band beside its content and displayed times differently from calendar cards.

## Root cause

The outer dialog kept its default width while its panel was capped at 32 rem. The preview used `toLocaleString` independently of the calendar time format.

## Fix

Set the desktop frame width and let the panel fill it. Use `formatEventSchedule` in the event replacement view with the viewer's time-format setting.

## How it was found

_not recorded_

## Prevention

Update `EventReplacementDialog.test.tsx` and `features/calendar/browser-test/composer.browser.e2e.ts`.

## Prior art

None found.
