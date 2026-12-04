---
pr: 13053
title: "fix(calendar): name the same month on phone as on desktop"
date: 2026-12-02
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/month-drawer.test.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/month-drawer.tsx"
  - "apps/web/src/features/calendar/primitives/create-month-wheel-picker.test.ts"
  - "apps/web/src/features/calendar/primitives/create-month-wheel-picker.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): name the same month on phone as on desktop

[#13053](https://github.com/macro-inc/macro/pull/13053), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On phone, Calendar's month island named a week after its first visible day, while the desktop header names it after the date the calendar is on, so a week running from late November into December read November on phone and December on desktop. The phone island and its month wheels now use the desktop title's date, and the wheels keep that date's week of the month when the month changes (from that week, picking another month now lands on its first week instead of its fifth).

| Before | After |
| --- | --- |
|  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/views/mobile/month-drawer.test.tsx`
- `apps/web/src/features/calendar/primitives/create-month-wheel-picker.test.ts`

## Prior art

_not recorded_
