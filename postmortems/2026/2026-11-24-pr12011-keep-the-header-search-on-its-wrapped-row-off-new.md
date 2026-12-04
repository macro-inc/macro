---
pr: 12011
title: "fix(calendar): keep the header Search on its wrapped row, off New"
date: 2026-11-24
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): keep the header Search on its wrapped row, off New

[#12011](https://github.com/macro-inc/macro/pull/12011), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

https://macro.com/app/task/01a20cc8-e851-719c-b9a7-309057e47cee (Macro agent session: https://macro.com/app/agent/23844067-fb0c-5889-8c42-ec64a72281f5)

## Fix

In a narrow Calendar header the Search overlay now hangs from the bottom of the controls box, so it stays on the row its slot wrapped onto, and opening it there no longer hides the controls above it; the period controls' own row also wraps, so at 320px Today isn't cut off.

## How it was found

_not recorded_

## Prevention

The native E2E now also checks 360px and 320px, with Search closed and open; `native:e2e:smoke` passes on this branch and fails at 360px on main. Calendar view unit tests and `just check` pass. Screenshots from the native E2E (desktop app):

| After | |
| --- | --- |
| 360px: Search on its own row |  |
| 360px, Search open: controls stay in view |  |
| 320px: every control inside the pane |  |
| 320px, Search open |  |
| 800px, one row: unchanged |  |
| 800px, Search open over the controls, as before |  |

## Prior art

_not recorded_
