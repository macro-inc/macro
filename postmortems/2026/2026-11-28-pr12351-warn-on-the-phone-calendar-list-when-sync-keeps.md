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
source: enriched
---

# fix(calendar): warn on the phone calendar list when sync keeps failing

[#12351](https://github.com/macro-inc/macro/pull/12351), merged 2026-11-28.

## Symptom

A mobile calendar drawer made a repeatedly failing calendar look healthy.

## Root cause

`MobileCalendarSidebar` rendered its own calendar label and did not use the shared sync-warning component.

## Fix

Render `CalendarSourceLabel` in `calendar-sidebar.tsx`. Show the translated sync failure beneath the source name on touch devices.

## How it was found

_not recorded_

## Prevention

`calendar-sidebar.test.tsx` checks failure text and that the affected calendar remains toggleable.

## Prior art

- [#12346](https://github.com/macro-inc/macro/pull/12346): updated the phone calendar source rows to mark subscriptions.
