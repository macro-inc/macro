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
source: backfilled
---

# fix(tasks): unlink both dates from the dates pill

[#11901](https://github.com/macro-inc/macro/pull/11901), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Unlink on a task's dates pill now clears what the pill shows: the start and the due date in one step, as Clear both does in the picker. It is offered whenever either date is set. Before, it cleared only the due date (a range pill turned into "Nov 23 →") and was hidden on a pill showing only a start, so a start could not be cleared from the pill.

The pill belongs to the Due Date property, so `InlinePropertyValue` takes an optional `unlink` that says when Unlink is offered and what it clears. The task's title pills pass it for the dates pill while start dates are on. With the flag off, and for every other pill, Unlink is unchanged. The project header pill and the composer pill offer no Unlink, so nothing changes there.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/InlinePropertyValue.test.tsx`
- `apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx`

## Prior art

_not recorded_
