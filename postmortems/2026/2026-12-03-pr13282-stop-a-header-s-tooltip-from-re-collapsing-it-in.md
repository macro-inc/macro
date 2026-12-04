---
pr: 13282
title: "fix(desktop): stop a header's tooltip from re-collapsing it in a loop"
date: 2026-12-03
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/signal/create-label-collapse.test.ts"
  - "apps/web/src/lib/core/signal/create-label-collapse.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): stop a header's tooltip from re-collapsing it in a loop

[#13282](https://github.com/macro-inc/macro/pull/13282), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-67: Linux E2E smoke fails: Calendar Search events button does not open the search field at 320px

## Fix

A tooltip opening inside a header that collapses its labels (`createLabelCollapse` with `watchContent`) added an empty portal text node, which re-measured the header, remounted Search events, reopened its tooltip and measured again every ~200ms, so a press and release landed on different buttons and the click was lost. The content watcher now ignores mutations that only add or remove empty text nodes or comments.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** /home/eric/state/factories/desktop-factory/log/queue/20261203-084950-ae3b (smoke on this branch @ 26f7737: 11/11); compareRuns: smoke fixed, nothing broken (/home/eric/state/factories/desktop-factory/log/fixes/calendar-search-320/evidence/compare-runs.json). Locally 6/6 smoke runs that reached the Calendar step passed, and the full suite passed once (evidence/after/).
- **Checks:** `just check`, `tsc --noEmit` for apps/web, vitest `src/lib/core/signal` (new `changesContent` tests) and `email-search-navigation.test.tsx`

## Prior art

_not recorded_
