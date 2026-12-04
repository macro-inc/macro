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
source: backfilled
---

# fix(search): keep the Searching label off when only the main thread stalled

[#10599](https://github.com/macro-inc/macro/pull/10599), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The delayed "Searching…" label (`createSteadyFlag`, used by Cmd+K, phone name search and the mentions menu) timed its delay on the main thread. When the thread was blocked for longer than the delay, the overdue timer could fire before the task carrying the answer, and the label then showed for its full hold although nothing was pending. The label now turns on from a second zero-delay timer, so work queued behind the first one runs first and cancels it; a search that is really still pending shows the label one beat later.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/steady-flag.test.ts`

## Prior art

_not recorded_
