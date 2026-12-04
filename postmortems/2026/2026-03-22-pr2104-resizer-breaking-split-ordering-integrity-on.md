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
source: backfilled
---

# fix(spltis): resizer breaking split ordering integrity on history navigation

[#2104](https://github.com/macro-inc/macro/pull/2104), merged 2026-03-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fix split panels rendering in wrong order on browser back navigation

When two splits are open (e.g. /component/channels + /channel/<id>), closing the left split and then using browser back navigation restores the correct URL but renders the panels on the wrong sides.

Root cause: Resize.Panel passes its index prop to solver.addPanel(panel, index), which uses a falsy guard to check the index:

```typescript
let index = ndx && ndx < order().length ? ndx : order().length;
```
When index === 0, 0 is falsy in JS, so the panel is appended at the end instead of inserted at position 0.

Fix: Replace the truthiness check with a null check: ndx != null && ndx < order().length.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/core/component/Resize/solver.test.ts`

## Prior art

_not recorded_
