---
pr: 12329
title: "fix(desktop): check the redesigned Calendar search in native E2E and let clicks through hidden popups"
date: 2026-11-27
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Tooltip.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSearch.tsx"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/driver.ts"
  - "apps/web/tests/native/fixtures/bootstrap.ts"
  - "apps/web/tests/native/fixtures/server.ts"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(desktop): check the redesigned Calendar search in native E2E and let clicks through hidden popups

[#12329](https://github.com/macro-inc/macro/pull/12329), merged 2026-11-27.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-44: Linux E2E smoke and full fail: Calendar header has no 'Search events' button on desktop since the calendar redesign

## Fix

The calendar redesign replaced the wide desktop Search events button with a labelled field, so the harness waited for a button that no longer renders; it now finds the search by its label, and the four requests the app newly makes get fixtures. With the narrow checks running again, they caught a regression: the hidden, empty results popup and the Search button's tooltip both sat over the month picker and New and took their clicks (Kobalte sets inline `pointer-events: auto` on the content and wraps it in a same-sized positioner), so the hidden popup and all tooltips now let clicks through.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** factory log directory, `fixes/e2e-cal-search/evidence/after-smoke.log` (on the PR's head commit): smoke passes, including `PASS: Calendar header fits 440px to 320px windows` and the end-of-run check for no unimplemented fixture requests; `after-full.log`: the full suite passes too.
- **Checks:** `just check`, `bunx vitest run src/features/calendar-view/components src/components/ui/components/Tooltip.test.tsx` (133 passed), `bun run native:e2e:smoke`, `bun run native:e2e`. `native:e2e:fixtures` (1 matrix test, a channel's `autoJoinTeam`) and `native:e2e:check` (TS2367 in `developmentProxy.ts`) fail the same way without this change.

## Prior art

_not recorded_
