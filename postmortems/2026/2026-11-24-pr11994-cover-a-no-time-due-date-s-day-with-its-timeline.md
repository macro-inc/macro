---
pr: 11994
title: "fix(tasks): cover a no-time due date's day with its timeline bar"
date: 2026-11-24
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/components/gantt/gantt-bar.test.ts"
  - "apps/web/src/components/gantt/gantt-bar.tsx"
  - "apps/web/src/components/gantt/gantt-time.test.ts"
  - "apps/web/src/components/gantt/gantt-time.ts"
  - "apps/web/src/features/property/utils/start-due.test.ts"
  - "apps/web/src/features/property/utils/start-due.ts"
severity: user-facing
source: enriched
---

# fix(tasks): cover a no-time due date's day with its timeline bar

[#11994](https://github.com/macro-inc/macro/pull/11994), merged 2026-11-24.

## Symptom

A timed timeline bar with an untimed due date stopped at the beginning of the due day, and its start could not be dragged onto that day.

## Root cause

`Gantt.Bar` drew the due end using its stored midnight instant, while drag and save calculations also treated that instant as the endpoint.

## Fix

`gantt-bar.tsx` draws no-time ends through the end of the date and normalizes no-time starts to the beginning of the day. `rescheduledStartDue` orders and normalizes the stored dates so dragging does not trigger an unintended server pullback.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/gantt/gantt-bar.test.ts`, `gantt-time.test.ts`, and `apps/web/src/features/property/utils/start-due.test.ts` cover drawing, dragging, and saved date ordering.

## Prior art

- [#11977](https://github.com/macro-inc/macro/pull/11977): Treated untimed timeline values as calendar days.
- [#11983](https://github.com/macro-inc/macro/pull/11983): Moved untimed dates by whole days during a drag.
