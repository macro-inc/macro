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
source: enriched
---

# fix(split-layout): hold last layout when the resize zone measures zero

[#6123](https://github.com/macro-inc/macro/pull/6123), merged 2026-09-02.

## Symptom

Opening the task compose popover over a freshly loaded single split could blank the split behind it.

## Root cause

`createResizeSolver` in `Resize/solver.ts` computed new shares from a stale zero-size measurement and collapsed the panel to zero width.

## Fix

The solver returns without changing the last layout or consuming the pending solve when the zone size is nonpositive. It uses the new measurement once the zone reports a positive size.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/Resize/solver.test.ts` checks that a single split holds its width at zero measurement and resizes after a valid reading.

## Prior art

None found.
