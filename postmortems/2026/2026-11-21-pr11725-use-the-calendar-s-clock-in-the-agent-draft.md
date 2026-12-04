---
pr: 11725
title: "fix(calendar): use the calendar's clock in the agent draft preview"
date: 2026-11-21
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/browser-test/tool-preview.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/tool-preview.html"
  - "apps/web/src/features/calendar/browser-test/tool-preview.tsx"
  - "apps/web/src/features/calendar/browser-test/vite.config.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/EventPreview.tsx"
severity: user-facing
source: enriched
---

# fix(calendar): use the calendar's clock in the agent draft preview

[#11725](https://github.com/macro-inc/macro/pull/11725), merged 2026-11-21.

## Symptom

The calendar preview under an agent event draft could show 12-hour labels while the form used the user's 24-hour preference.

## Root cause

`CalendarToolEventPreview` set the grid's time format from `getDefaultCalendarTimeFormat`, which uses the locale.

## Fix

`EventPreview.tsx` reads `useCalendarPreferences` and passes its persisted time format to the grid. The form and preview now show the same clock.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar/browser-test/tool-preview.browser.e2e.ts` checks both time formats in the real preview.

## Prior art

- [#11701](https://github.com/macro-inc/macro/pull/11701): Applied the persisted time format to the calendar event editors.
