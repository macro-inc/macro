---
pr: 12984
title: "fix(scheduling): point Availability and Booking page at connecting a calendar"
date: 2026-12-03
area: "scheduling"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/booking-links.mdx"
  - "apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts"
  - "apps/web/src/features/scheduling/components/connect-calendar-prompt.tsx"
  - "apps/web/src/features/scheduling/views/owner-settings-section.tsx"
  - "apps/web/src/features/scheduling/views/settings-view.test.tsx"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(scheduling): point Availability and Booking page at connecting a calendar

[#12984](https://github.com/macro-inc/macro/pull/12984), merged 2026-12-03.

## Symptom

Without a connected calendar, Availability offered an unusable create action and Booking page saves displayed raw HTTP 400 errors.

## Root cause

Those settings tabs still showed setup controls when the backend could not create a personal booking page.

## Fix

Extract `ConnectCalendarPrompt` and show it in the affected scheduling tabs when calendar setup is required. Keep tabs for existing saved pages.

## How it was found

_not recorded_

## Prevention

Add settings and browser coverage in `features/scheduling/views/settings-view.test.tsx` and `browser-test/booking.browser.e2e.ts`.

## Prior art

- [#12792](https://github.com/macro-inc/macro/pull/12792): Made a connected calendar a prerequisite for the personal booking link.
