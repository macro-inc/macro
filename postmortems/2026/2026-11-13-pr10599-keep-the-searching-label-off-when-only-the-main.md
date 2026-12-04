---
pr: 10599
title: "fix(search): keep the Searching label off when only the main thread stalled"
date: 2026-11-13
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/util/steady-flag.test.ts"
  - "apps/web/src/lib/core/util/steady-flag.ts"
severity: user-facing
source: enriched
---

# fix(search): keep the Searching label off when only the main thread stalled

[#10599](https://github.com/macro-inc/macro/pull/10599), merged 2026-11-13.

## Symptom

The delayed Searching label could briefly appear after the search had already produced its result during a main-thread stall.

## Root cause

The original `createSteadyFlag` timer could run before the queued result task when the blocked thread resumed.

## Fix

Queue activation through a second zero-delay timer in `steady-flag.ts`. A queued result can clear pending state and cancel activation before the label is shown.

## How it was found

_not recorded_

## Prevention

Add blocked-thread ordering coverage in `apps/web/src/lib/core/util/steady-flag.test.ts`.

## Prior art

- [#10292](https://github.com/macro-inc/macro/pull/10292): Earlier change to delay the mentions menu search status.
