---
pr: 13081
title: "fix(desktop): wrap the calendar header when a narrow pane has no room"
date: 2026-12-02
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
severity: user-facing
source: backfilled
---

# fix(desktop): wrap the calendar header when a narrow pane has no room

[#13081](https://github.com/macro-inc/macro/pull/13081), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-63: Linux E2E smoke and full fail: Calendar header cuts off Choose month at 440px

## Fix

The one-row desktop calendar header kept every control at a fixed size, so in a narrow pane the month title shrank to a few pixels and clipped its Choose month button. The header now wraps its actions below the date controls once the title can't keep a short label's width (a wide pane stays one row, with the title truncating as before), and in a wrapped header an open Search takes its own row instead of covering the controls.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `~/state/factories/desktop-factory/log/queue/20261202-085201-68bd/{smoke,full}/output.log` (this branch plus de472a3, on a throwaway branch): smoke and full pass, "PASS: Calendar header fits 440px to 320px windows"; compareRuns against 20261202-081634-f498 reports smoke and full fixed.
- **Checks:** `just check`, `bun run type-check`, `bunx vitest run src/features/calendar-view/components/Header.test.tsx` (18 pass), native E2E smoke and full locally. Two other calendar tests (`calendar-view.test.tsx` phone day-sheet, `use-event-editor.test.ts` imported point) fail identically with origin/main's Header.tsx, so they are unrelated.

## Prior art

_not recorded_
