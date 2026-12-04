---
pr: 13466
title: "fix(teammate): a call's brain reads its jobs, and hand-offs start at once"
date: 2026-12-03
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/calls/DESIGN.md"
  - "packages/teammate/behavior/capabilities/calls/brain.ts"
  - "packages/teammate/behavior/capabilities/calls/context/voice.ts"
  - "packages/teammate/behavior/capabilities/calls/rules.md"
  - "packages/teammate/behavior/capabilities/calls/test/pi-brain.test.ts"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
severity: user-facing
source: backfilled
---

# fix(teammate): a call's brain reads its jobs, and hand-offs start at once

[#13466](https://github.com/macro-inc/macro/pull/13466), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Asked mid-call how a job was going, a teammate had no way to look and improvised a shell command that timed out. The call rules also said handed-off work runs "after the call", which stopped being true once jobs got their own pool: the teammate told its owner the wrong thing, wrote it into the task, and the job then held itself until the call ended.

## Fix

- `job_status`, a new tool on the call's brain, reads the jobs in flight (`work.inFlight`, the same text `listLater` gives a wake).
- The `hand_off` tool and `calls/rules.md` say the job starts now, outside the call, and never waits for it; the tool's answer names the job id and says it started.
- Every tool the call's brain runs, its shell included, is a `call.brain.tool` span with the tool name and outcome.
- `DESIGN.md` and the prompt snapshot follow.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/calls/test/pi-brain.test.ts`

## Prior art

_not recorded_
