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
source: backfilled
---

# fix(calendar): use the calendar's clock in the agent draft preview

[#11725](https://github.com/macro-inc/macro/pull/11725), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Under an agent's event draft, the small calendar preview labeled its hours and the drafted block on the locale's clock (2pm, 2–3pm) on a calendar set to 24-hour, while the form above it read 14:00. The preview now passes the persisted calendar time format from `useCalendarPreferences` to its grid, as the event editors do since #11701. A new fixture in the calendar browser suite mounts the real preview over the suite's stubbed routes and checks both clocks.

| 24-hour | 12-hour |
| --- | --- |
|  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/browser-test/tool-preview.browser.e2e.ts`
- `apps/web/src/features/calendar/browser-test/tool-preview.html`
- `apps/web/src/features/calendar/browser-test/tool-preview.tsx`
- `apps/web/src/features/calendar/browser-test/vite.config.ts`

## Prior art

_not recorded_
