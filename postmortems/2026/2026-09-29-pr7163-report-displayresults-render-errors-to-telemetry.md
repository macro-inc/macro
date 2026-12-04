---
pr: 7163
title: "fix(web): report DisplayResults render errors to telemetry"
date: 2026-09-29
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/parts/DisplayResultsToolCall.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/DisplayResultsToolCall.tsx"
  - "apps/web/src/features/dynamic-ui/render.tsx"
severity: user-facing
source: backfilled
---

# fix(web): report DisplayResults render errors to telemetry

[#7163](https://github.com/macro-inc/macro/pull/7163), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

A prod agent session (01a0e9a2-8111-7442-9c64-7feebb54dc65) finished its turn server-side, then its `DisplayResults` list of 20 tasks rendered as:

> Failed to render view: TypeError: can't access property "type", e is undefined

Datadog had zero records of it. Both dynamic-ui error boundaries draw their fallback and drop the error.

## Fix

- `Compose` (dynamic-ui/render.tsx) and `DisplayResultsToolCall` now call `Telemetry.error(err, …)` before rendering their fallback. That records exception type, message and stack; prod ships source maps. `Compose` also tags the widget types in the view.
- Test: a throwing view is reported with `surface: 'display-results'`.

## How it was found

_not recorded_

## Prevention

- `bunx vitest run src/features/block-agent/component/parts/DisplayResultsToolCall.test.tsx src/features/dynamic-ui` — passes
- biome check clean
- Not exercised in a browser.

## Prior art

_not recorded_
