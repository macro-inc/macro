---
pr: 13342
title: "fix(teammate): mark the runtime's own schedules internal where they are set"
date: 2026-12-03
area: "teammate"
crates:
  - "muppet"
  - "teammate"
paths:
  - "packages/muppet/utilities/schedules/schedule.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/schedules.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/test/schedules.test.ts"
  - "packages/teammate/behavior/capabilities/secrets/context.ts"
  - "packages/teammate/behavior/capabilities/secrets/ports.ts"
  - "packages/teammate/behavior/capabilities/self/index.ts"
  - "packages/teammate/behavior/capabilities/skills/self.ts"
  - "packages/teammate/behavior/capabilities/status/DESIGN.md"
  - "packages/teammate/behavior/capabilities/status/compose.ts"
  - "packages/teammate/behavior/capabilities/status/context.ts"
  - "packages/teammate/behavior/capabilities/status/test/status.test.ts"
  - "packages/teammate/behavior/events/handlers/chat.ts"
  - "packages/teammate/behavior/events/handlers/heartbeat.ts"
  - "packages/teammate/behavior/events/handlers/identity.ts"
  - "packages/teammate/behavior/events/handlers/later.ts"
  - "packages/teammate/behavior/events/handlers/migrations.ts"
  - "packages/teammate/behavior/index.ts"
severity: user-facing
source: backfilled
---

# fix(teammate): mark the runtime's own schedules internal where they are set

[#13342](https://github.com/macro-inc/macro/pull/13342), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

QA #7 came back: a new agent's idle line (and the screen footer that shows it) read "Next: migrations check, tomorrow 16:25". The status line skipped the runtime's own schedules by a hand-kept list of names, and that list missed the migrations check. Any new built-in schedule would have leaked the same way.

## Fix

- muppet's schedule schema takes an optional `internal` flag: the runtime's own machinery, never shown to people as what is next.
- Every schedule the runtime sets marks it at the source: the standing ones (heartbeat, revert check, weekly reflection), the job scan and quiet checks, the migrations check, the secrets poll, the introduction and its retries, revert and fallback wakes. Retiming a schedule keeps the flag.
- `ensureInternal` (`capabilities/heartbeat/schedules.ts`) adds a missing built-in schedule, and marks one an agent already has from before the flag, keeping its timing and pause.
- The status line (`upcoming`) skips flagged schedules. The list of names in `behavior/index.ts` is gone.

Tests: the status test now has an internal `migrations-check` that is not on any list; the heartbeat tests check every standing schedule is marked and that marking keeps an agent's timing and pause. Agents pick this up with the next teammate image.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/heartbeat/test/schedules.test.ts`
- `packages/teammate/behavior/capabilities/status/test/status.test.ts`

## Prior art

_not recorded_
