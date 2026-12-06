---
pr: 8640
title: "fix(calendar): open a calendar notification in the calendar split that is already open"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/calendar-navigation.test.ts"
  - "apps/web/src/features/calendar-view/calendar-navigation.ts"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/home/home-calendar-preview.test.ts"
  - "apps/web/src/features/home/home-calendar-preview.ts"
  - "apps/web/src/features/home/home-view-context.tsx"
  - "apps/web/src/features/home/home-view.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(calendar): open a calendar notification in the calendar split that is already open

[#8640](https://github.com/macro-inc/macro/pull/8640), merged 2026-10-23.

## Symptom

Opening a calendar notification from Home could show a second calendar when one was already open.

## Root cause

Home preview activated its inline calendar without routing through `openCalendarView`.

## Fix

`home-calendar-preview.ts` uses the open Calendar split for event rows. `calendar-navigation.ts` accepts an `activate` option so clicking or pressing Enter can focus it while list browsing only changes its event.

## How it was found

_not recorded_

## Prevention

`calendar-navigation.test.ts` and `home-calendar-preview.test.ts` cover retargeting with and without activation.

## Prior art

None found.
