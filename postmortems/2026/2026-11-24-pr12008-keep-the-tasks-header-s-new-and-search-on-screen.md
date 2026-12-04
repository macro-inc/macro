---
pr: 12008
title: "fix(desktop): keep the Tasks header's New and Search on screen in a narrow window"
date: 2026-11-24
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/tasks-view/components/TasksControls.tsx"
  - "apps/web/src/features/tasks-view/components/TasksHeader.tsx"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/tasks.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: backfilled
---

# fix(desktop): keep the Tasks header's New and Search on screen in a narrow window

[#12008](https://github.com/macro-inc/macro/pull/12008), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-32: Tasks list header pushes Search, New, Sort and Group by off screen in a narrow window

## Fix

The Tasks list header kept all its actions in one row that scrolled out of the pane, so in a narrow window New and Search, then Sort and Group by, ended up past its edge. It now uses `createLabelCollapse`, as Email's header does: it hides the layout switch, then Sort and Group by (and the `s` sort key), before New or Search would leave the pane, and brings them back once there is room.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-32/evidence/after-smoke.log`: `native:e2e:smoke` passes, including "Tasks header fits 520px to 400px windows and restores its controls". At each width every header control is inside the header and New and Search are shown; after the restore the layout switch and Group by are back.
- **Checks:** `just check`, `bun run type-check`, `bunx vitest run src/features/tasks-view src/components/view-shell/ListHeader.test.tsx src/lib/core/signal` (188 pass). The Tasks Playwright suites (`task-filters`, `project-grouping`) couldn't run on this host because its Playwright Chromium lacks `libnspr4.so`, so CI covers them. `native:e2e:check` reports one error in `developmentProxy.ts`, which is the same on main.

## Prior art

_not recorded_
