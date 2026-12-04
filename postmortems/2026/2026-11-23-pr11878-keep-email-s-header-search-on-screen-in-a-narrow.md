---
pr: 11878
title: "fix(desktop): keep Email's header Search on screen in a narrow window"
date: 2026-11-23
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailControls.tsx"
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/lib/core/signal/create-label-collapse.ts"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/driver.ts"
  - "apps/web/tests/native/fixtures/server.ts"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: backfilled
---

# fix(desktop): keep Email's header Search on screen in a narrow window

[#11878](https://github.com/macro-inc/macro/pull/11878), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-29: Email list header's Search button is cut off at the window's right edge when the window is 400px wide

## Fix

At 400px the Focus/Signal/Noise tabs, the reading pane toggle and Search did not fit the Email list header, so Search was laid out past its edge. The header now hides its view options (Focus sort, reading pane toggle) with the shared `createLabelCollapse` only when its actions would overflow, and `fitsOnOneLine` and `watchContent` look through `display: contents` wrappers so the options come back when there is room.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/mail-header-search-narrow/evidence/after-smoke.log`: "PASS: Email header fits a 400px window and restores its view options", with the rest of the smoke suite passing.
- **Checks:** `just check`, `bun run type-check`, vitest for `src/lib/core/signal`, `src/features/email-view`, `src/features/email-thread`, `src/features/reviews-view`, `src/features/saved-views` (all pass), the Reviews header Playwright suite (shares `createLabelCollapse`; 8/8 in two runs), `native:e2e:smoke` before and after. `native:e2e:fixtures` has one failure (`autoJoinTeam` in the matrix capsules) that also fails on main.

## Prior art

_not recorded_
