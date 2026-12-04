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
source: backfilled
---

# fix(time-tracking): show a timer whose change got no answer

[#11976](https://github.com/macro-inc/macro/pull/11976), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When the connection drops, a timer change can land on the server while its reply and the push to the person's sessions are both lost, so the tab kept showing the old timer until a reload. A timer change that ends without a server answer now re-reads the running timer before the next press is allowed, and the change itself is never resent, since a second start would stop and save the first; a refusal the server answered is left as it is, and the reconnect path already re-reads. The agent guide's timer section now says so, and its Undo order matches the code (restart first, then delete the saved entry).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/time-tracking/primitives/running-timer.test.ts`

## Prior art

_not recorded_
