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
source: backfilled
---

# fix(scheduling): point Availability and Booking page at connecting a calendar

[#12984](https://github.com/macro-inc/macro/pull/12984), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

For someone with no calendar connected, a personal booking page can't be started (#12792). The Availability tab still invited them to "Create a schedule" with no way to do it, and saving the Booking page showed a raw "HTTP error! status: 400". Both tabs now show the same "Connect your calendar" prompt as the Booking links tab, moved into a shared `ConnectCalendarPrompt`. Pages saved before keep their tabs, and the customer docs and agent guide say which tabs wait for a calendar.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts`
- `apps/web/src/features/scheduling/views/settings-view.test.tsx`

## Prior art

_not recorded_
