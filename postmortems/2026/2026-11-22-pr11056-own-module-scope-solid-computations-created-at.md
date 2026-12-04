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
source: enriched
---

# fix(web): own module-scope Solid computations created at startup

[#11056](https://github.com/macro-inc/macro/pull/11056), merged 2026-11-22.

## Symptom

App startup and reload emitted Solid ownership warnings.

## Root cause

Startup modules created memos, effects, cleanup hooks, and JSX at module scope without an owner.

## Fix

App-lifetime reactive state in modules including `themeSignals.ts` and `tabFocus.ts` gets a root, and window listeners are registered directly. `FormatTools.tsx` and `trust-details.tsx` defer JSX creation until the component renders.

## How it was found

A native end-to-end run reproduced ten startup warnings and twelve after reload.

## Prevention

`apps/web/src/lib/core/signal/module-ownership.test.ts` adds a module ownership check.

## Prior art

None found.
