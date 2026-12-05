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
source: enriched
---

# fix(time-tracking): drop the task's name from the stop toasts

[#13498](https://github.com/macro-inc/macro/pull/13498), merged 2026-12-03.

## Symptom

Stopping a timer showed a toast that repeated the task name already visible on the page, row, or running timer card.

## Root cause

In `timer-actions.ts`, log and short-timer messages used the task name even when the user explicitly stopped that same task.

## Fix

Use task-free copy for ordinary stop results. Keep the other task's name when starting a new timer also stops or settles the earlier one.

## How it was found

_not recorded_

## Prevention

Add stop, switch, and long-timer toast checks in `features/time-tracking/views/shared/timer-actions.test.ts`.

## Prior art

- [#12885](https://github.com/macro-inc/macro/pull/12885): Introduced the under-30-second timer outcome whose toast is updated.
