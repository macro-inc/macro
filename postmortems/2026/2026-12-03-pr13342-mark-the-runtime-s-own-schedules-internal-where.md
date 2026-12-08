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
source: enriched
---

# fix(teammate): mark the runtime's own schedules internal where they are set

[#13342](https://github.com/macro-inc/macro/pull/13342), merged 2026-12-03.

## Symptom

An agent's idle status could show an internal migrations check as its next scheduled activity.

## Root cause

The status code used a manually maintained list of internal schedule names, which omitted the migrations check.

## Fix

Add an optional `internal` field to the schedule schema and set it where runtime schedules are created or restored. Use the field when choosing the next visible schedule.

## How it was found

QA reported the migrations check in a new agent's idle line.

## Prevention

`schedules.test.ts` and `status.test.ts` cover internal marking and exclusion.

## Prior art

None found.
