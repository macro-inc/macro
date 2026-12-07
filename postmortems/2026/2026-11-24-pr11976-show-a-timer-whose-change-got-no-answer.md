---
pr: 11976
title: "fix(time-tracking): show a timer whose change got no answer"
date: 2026-11-24
area: "time-tracking"
crates:
  - "web"
paths:
  - "apps/web/src/features/time-tracking/primitives/running-timer.test.ts"
  - "apps/web/src/features/time-tracking/primitives/running-timer.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(time-tracking): show a timer whose change got no answer

[#11976](https://github.com/macro-inc/macro/pull/11976), merged 2026-11-24.

## Symptom

A timer change could reach the server while its reply and push were lost, leaving the tab on the old timer.

## Root cause

`createRunningTimer` returned the write outcome without refreshing server state when the outcome was unknown.

## Fix

`running-timer.ts` refreshes the running timer after an unanswered write before enabling another press. It avoids resending a write that may have succeeded.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/time-tracking/primitives/running-timer.test.ts` covers a lost start response and a definite refusal.

## Prior art

None found.
