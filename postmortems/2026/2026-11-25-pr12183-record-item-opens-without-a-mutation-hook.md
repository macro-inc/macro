---
pr: 12183
title: "fix(web): record item opens without a mutation hook"
date: 2026-11-25
area: "web"
crates:
  - "web"
paths:
  - ".agents/rules/web/solid.md"
  - "apps/web/src/lib/core/internal/BlockLoader.test.tsx"
  - "apps/web/src/lib/core/internal/track-open-ownership.test.ts"
  - "apps/web/src/lib/core/internal/track-open.test.ts"
  - "apps/web/src/lib/core/internal/track-open.ts"
  - "apps/web/src/lib/core/internal/trackBlockOpened.test.ts"
  - "apps/web/src/lib/core/internal/trackBlockOpened.ts"
  - "apps/web/src/lib/queries/history/history.ts"
  - "apps/web/src/lib/queries/history/tests/cached-view.test.tsx"
severity: user-facing
source: enriched
---

# fix(web): record item opens without a mutation hook

[#12183](https://github.com/macro-inc/macro/pull/12183), merged 2026-11-25.

## Symptom

Opening items repeatedly kept old UI computations and history mutations alive after views closed.

## Root cause

After awaiting a lazy import, `trackOpen` invoked a Solid mutation hook without an owner. Its computations and mutation cache subscription were never disposed.

## Fix

Use module-scope mutation options and an imperative history write from `track-open.ts`. Document the owner boundary in the Solid rules.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/internal/track-open-ownership.test.ts` checks that tracking an open leaves neither computations nor a cached mutation behind.

## Prior art

- [#6889](https://github.com/macro-inc/macro/pull/6889): It addressed leaks from query lifecycle ownership.
