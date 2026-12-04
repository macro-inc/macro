---
pr: 2104
title: "fix(spltis): resizer breaking split ordering integrity on history navigation"
date: 2026-03-22
area: "spltis"
crates: []
paths:
  - "js/app/packages/core/component/Resize/solver.test.ts"
  - "js/app/packages/core/component/Resize/solver.ts"
severity: user-facing
source: enriched
---

# fix(spltis): resizer breaking split ordering integrity on history navigation

[#2104](https://github.com/macro-inc/macro/pull/2104), merged 2026-03-22.

## Symptom

Closing the left split and using browser Back restored the URL but displayed the two panels in the wrong order.

## Root cause

`createResizeSolver.addPanel` used a truthiness check for `ndx`, so an insertion at index zero went to the end.

## Fix

`Resize/solver.ts` accepts any non-null index within the current order. A restored panel can be inserted at index zero.

## How it was found

_not recorded_

## Prevention

`Resize/solver.test.ts` covers insertion at zero and at a specific index, appending without an index, and avoiding duplicate panels.

## Prior art

None found.
