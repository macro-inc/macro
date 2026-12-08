---
pr: 11985
title: "fix(time-tracking): say nothing when a lost timer change landed"
date: 2026-11-24
area: "time-tracking"
crates:
  - "web"
paths:
  - "apps/web/src/features/time-tracking/primitives/running-timer.test.ts"
  - "apps/web/src/features/time-tracking/primitives/running-timer.ts"
  - "apps/web/src/features/time-tracking/queries/write-result.ts"
  - "apps/web/src/features/time-tracking/views/shared/timer-actions.test.ts"
  - "apps/web/src/features/time-tracking/views/shared/timer-actions.ts"
  - "apps/web/src/features/time-tracking/views/shared/timer-lost-reply.test.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(time-tracking): say nothing when a lost timer change landed

[#11985](https://github.com/macro-inc/macro/pull/11985), merged 2026-11-24.

## Symptom

After a timer write lost its reply, the app could show the updated timer and still report that the write failed.

## Root cause

The recovery read updated state but did not classify the matching timer as evidence that the original write committed.

## Fix

The timer write path reconciles the observed timer before announcing the outcome. A confirmed commit with a missing reply is quiet, and reply-dependent notices are omitted.

## How it was found

_not recorded_

## Prevention

`running-timer.test.ts`, `timer-actions.test.ts`, and `timer-lost-reply.test.ts` cover reconciliation and toast behavior.

## Prior art

- [#11976](https://github.com/macro-inc/macro/pull/11976): Added a timer reread after a change received no reply.
