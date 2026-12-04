---
pr: 12393
title: "fix(desktop): keep the Drive header's New and Search on screen in a narrow window"
date: 2026-11-28
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/views/drive-filter-menu.tsx"
  - "apps/web/src/features/drive-view/views/drive-header.tsx"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/fixtures/server.ts"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/files.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: backfilled
---

# fix(desktop): keep the Drive header's New and Search on screen in a narrow window

[#12393](https://github.com/macro-inc/macro/pull/12393), merged 2026-11-28.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-47: Drive header cuts off Search Drive and New in narrow windows

## Fix

The Drive list header kept Filter and Sort in place as the pane narrowed, pushing Search and then New past its edge; it now hides Sort, then Filter, with `createLabelCollapse` when its actions would overflow (as the Tasks and Email headers do) and brings them back once there is room. The native smoke suite gains a Drive check from 440px to 320px, and its fixture now serves the property catalog reads that had stopped the suite before its header checks.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-47/evidence/after-smoke.log`: `native:e2e:smoke` passes, including "Drive header fits 440px to 320px windows and restores its controls"
- **Checks:** `just check`, `bun run type-check`, `bun run test src/features/drive-view src/components/view-shell` (288 pass), `native:e2e:smoke`. `native:e2e:fixtures` (matrix `autoJoinTeam`) and `native:e2e:check` (`developmentProxy.ts`) fail the same way on main.

## Prior art

_not recorded_
