---
pr: 5531
title: "fix: truncate block names correctly"
date: 2026-08-10
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/PriorityCollapseOverflowSensor.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/components/app/split-layout/tests/createPriorityCollapser.test.ts"
severity: user-facing
source: enriched
---

# fix: truncate block names correctly

[#5531](https://github.com/macro-inc/macro/pull/5531), merged 2026-08-10.

## Symptom

Long split titles could be clipped at the edge instead of showing an ellipsis.

## Root cause

`PriorityCollapseOverflowSensor` could still have overflow after all registered items collapsed, and its max-content element lacked a final width cap.

## Fix

Register a last-priority cap equal to the sensor width. This allows shrinkable title content to ellipsize after the other items have collapsed.

## How it was found

_not recorded_

## Prevention

Added last-resort cap coverage in `split-layout/tests/createPriorityCollapser.test.ts`.

## Prior art

None found.
