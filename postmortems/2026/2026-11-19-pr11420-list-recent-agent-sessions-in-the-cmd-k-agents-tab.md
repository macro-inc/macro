---
pr: 11420
title: "fix(command): list recent agent sessions in the Cmd+K Agents tab"
date: 2026-11-19
area: "command"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/queries/entity-search.ts"
  - "apps/web/src/features/command/useCommandItems.test.ts"
severity: user-facing
source: backfilled
---

# fix(command): list recent agent sessions in the Cmd+K Agents tab

[#11420](https://github.com/macro-inc/macro/pull/11420), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

https://macro.com/app/task/01a1f159-794a-7b44-adc4-0796953f4914

## Fix

Cmd+K's Agents category read only the legacy `chat` Quick Access bucket; agent sessions live in `agent_session`, so they showed in All but never in Agents. The category now includes both buckets.

## How it was found

_not recorded_

## Prevention

Added a regression test in `useCommandItems.test.ts` (fails before the fix, passes after); `just check` passes. Before/after on the dev backend below.

## Prior art

_not recorded_
