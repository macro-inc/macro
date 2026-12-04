---
pr: 6123
title: "fix(split-layout): hold last layout when the resize zone measures zero"
date: 2026-09-02
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/Resize/solver.test.ts"
  - "apps/web/src/lib/core/component/Resize/solver.ts"
severity: user-facing
source: backfilled
---

# fix(split-layout): hold last layout when the resize zone measures zero

[#6123](https://github.com/macro-inc/macro/pull/6123), merged 2026-09-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Opening the task-compose popover over a freshly-loaded single-split view could blank the split behind it: the resize solver ran against a stale ResizeObserver measurement of 0 for the zone, collapsed the only panel to width 0, and with no further measurement it stuck. The solver now keeps the last good layout until the zone reports a real size again. The mention in the title is a red herring — the trigger is the popover mounting on a cold load.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/Resize/solver.test.ts`

## Prior art

_not recorded_
