---
pr: 12084
title: "fix(time-tracking): match the task's Time chip to the chips beside it"
date: 2026-11-25
area: "time-tracking"
crates:
  - "web"
paths:
  - "apps/web/src/features/time-tracking/components/time-pill.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(time-tracking): match the task's Time chip to the chips beside it

[#12084](https://github.com/macro-inc/macro/pull/12084), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Time chip in a task's property row used the `outline` pill and a 14px clock, so it read darker than the chips beside it, which use `secondary` with a `size-3 touch:size-4` icon. It now uses the same variant and icon size, so it shows the same fill, border, text color, height and icon as Status, Priority and the rest in light and dark, at desktop and on touch, with or without logged time. The change stays in `time-pill.tsx`; the chip appears only in that row, and the agent guide notes its look. There's no unit test, since the only thing to assert would be the class list.

| | Before | After |
| --- | --- | --- |
| Desktop, light |  |  |
| Desktop, dark |  |  |
| Phone, light |  |  |
| Phone, dark |  |  |

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
