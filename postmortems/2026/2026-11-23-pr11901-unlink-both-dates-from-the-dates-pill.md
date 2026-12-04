---
pr: 11901
title: "fix(tasks): unlink both dates from the dates pill"
date: 2026-11-23
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/InlinePropertyValue.test.tsx"
  - "apps/web/src/features/block-md/component/InlinePropertyValue.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.tsx"
severity: user-facing
source: enriched
---

# fix(tasks): unlink both dates from the dates pill

[#11901](https://github.com/macro-inc/macro/pull/11901), merged 2026-11-23.

## Symptom

Unlink on a task's date range cleared only the due date, and a start-only pill offered no Unlink action.

## Root cause

`InlinePropertyValue` used only the Due Date property to determine whether Unlink was available and what to clear.

## Fix

Give `InlinePropertyValue.tsx` an optional unlink callback and availability check. Use it in `InlineTaskProperties.tsx` to clear both task dates through the dates pill.

## How it was found

_not recorded_

## Prevention

`InlinePropertyValue.test.tsx` and `InlineTaskProperties.test.tsx` cover custom clearing, a date range, and a start-only pill.

## Prior art

None found.
