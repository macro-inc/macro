---
pr: 11056
title: "fix(web): own module-scope Solid computations created at startup"
date: 2026-11-22
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/FormatTools.tsx"
  - "apps/web/src/features/onboarding/components/trust-details.tsx"
  - "apps/web/src/features/theme/signals/themeSignals.ts"
  - "apps/web/src/lib/core/signal/module-ownership.test.ts"
  - "apps/web/src/lib/core/signal/tabFocus.ts"
  - "apps/web/src/lib/service-clients/service-connection/websocket.ts"
  - "apps/web/src/lib/service-clients/service-storage/websocket.ts"
severity: user-facing
source: backfilled
---

# fix(web): own module-scope Solid computations created at startup

[#11056](https://github.com/macro-inc/macro/pull/11056), merged 2026-11-22.

## Symptom

_not recorded_

## Root cause

Fixes https://github.com/macro-inc/macro/issues/11054

## Fix

Six startup modules created Solid memos, an effect, websocket state cleanups and components at module scope, with no owner. The app-lifetime memos and websocket state signals now get a `createRoot`, the tab focus listeners are added directly instead of in an effect, and the onboarding answers and format-menu list icons are thunks rendered under their component's owner.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/solid-root-warnings/evidence/after/`: the same native run logs 0 ownership warnings at startup and 0 after a reload. `after/unit-test.log`: the regression test passes for all 6 modules.
- **Checks:** `just check`, `bun run type-check`, `bunx vitest run --project core --project theme --project service-clients --project block-md` (839 tests), new `src/lib/core/signal/module-ownership.test.ts`. The format menu and onboarding answers were not checked in a browser. Their JSX is unchanged and now renders when the component mounts.

## Prior art

_not recorded_
