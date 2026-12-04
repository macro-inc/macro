---
pr: 13498
title: "fix(time-tracking): drop the task's name from the stop toasts"
date: 2026-12-03
area: "time-tracking"
crates:
  - "web"
paths:
  - "apps/web/src/features/time-tracking/views/shared/timer-actions.test.ts"
  - "apps/web/src/features/time-tracking/views/shared/timer-actions.ts"
  - "apps/web/src/lib/i18n/locales/en/time-tracking.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(time-tracking): drop the task's name from the stop toasts

[#13498](https://github.com/macro-inc/macro/pull/13498), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The toast after a timer stop named the task the person had just stopped, from that task's page, its row, or the running timer's card that already shows the name, so it now reads "Logged 42m" and "Nothing logged: under 30s". Messages where the name tells the person something new keep it: a start that stops a timer on another task (the switch toast, and the "Logged 9h on …" toast after a start settles another task's timer past the limit), the too-long-timer dialog, the running timer's label, and the timesheet's cell labels.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/time-tracking/views/shared/timer-actions.test.ts`

## Prior art

_not recorded_
