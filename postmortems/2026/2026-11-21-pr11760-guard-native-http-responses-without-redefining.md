---
pr: 11760
title: "fix(desktop): guard native HTTP responses without redefining their own properties"
date: 2026-11-21
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/util/response-observers.test.ts"
  - "apps/web/src/lib/core/util/response-observers.ts"
  - "apps/web/tests/native/fixtures/bootstrap.ts"
  - "apps/web/tests/native/fixtures/server.test.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): guard native HTTP responses without redefining their own properties

[#11760](https://github.com/macro-inc/macro/pull/11760), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-27: Linux E2E smoke and full fail at runner.ts:232: nativeHttpReachable returns false before the simulated outage

## Fix

A desktop app regression in native fetch, not a harness gap: the CRM response guards redefine a response's `clone` and decoders, but the native HTTP plugin defines `url`, `headers` and `clone` on each response as non-configurable, so every guarded GET or HEAD through `platformFetch` rejected with a TypeError once a CRM account was recorded. Guarded native responses now move (same stream) to a `Response` whose copies of those properties are configurable, and the fixture serves the CRM access proof the app now reaches.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `~/state/factories/desktop-factory/log/queue/20261121-084317-6251`: smoke, links, notifications and full all pass, and smoke prints `PASS: disconnected API with native cache reads`; `compareRuns` against the before run: fixed smoke and full, broken none.
- **Contains df-26:** this branch includes the df-26 fixture commit (notification settings) until that PR merges.
- **Checks:** `just check`, new unit tests in `response-observers.test.ts` (a plugin-shaped response through both guards; they failed before the fix), `bunx vitest run` on `response-observers`, `platformFetch` and `service-storage` (571 passed), `native:e2e:fixtures`. `native:e2e:check` fails on an existing error in `developmentProxy.ts`, which this branch does not touch.

## Prior art

_not recorded_
