---
pr: 12006
title: "fix(desktop): keep Calendar's header Search on screen in a narrow window"
date: 2026-11-24
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/Header.test.tsx"
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/driver.ts"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: backfilled
---

# fix(desktop): keep Calendar's header Search on screen in a narrow window

[#12006](https://github.com/macro-inc/macro/pull/12006), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-33: Calendar header pushes the Search events button off screen in a narrow window

## Fix

Calendar's top bar renamed the shared `@container/split-header` container, so New never dropped its label, and its period-controls row could only grow past the pane. The top bar now keeps the shared container, and the controls row shows Today as its icon (`createLabelCollapse`, as Email's header does) and then wraps Search below the other controls, so Search stays inside the pane.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-33/evidence/after-smoke.log`: native smoke passes, including "PASS: Calendar header fits 440px and 400px windows" and the restored full-width header.
- **Checks:** `just check`, `bun run check` (apps/web), app type check, `bunx vitest run src/features/calendar-view src/lib/core/signal` (160 tests), `bun run native:e2e:smoke`. `native:e2e:check` fails on an existing error in `developmentProxy.ts` that this branch does not touch.

## Prior art

_not recorded_
