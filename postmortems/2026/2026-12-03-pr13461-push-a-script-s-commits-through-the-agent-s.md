---
pr: 13461
title: "fix(teammate): push a script's commits through the agent's process"
date: 2026-12-03
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/AGENTS.md"
  - "packages/teammate/behavior/capabilities/heartbeat/context.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/land.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/live.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/remote.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/test/handlers.test.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/test/remote.test.ts"
severity: user-facing
source: enriched
---

# fix(teammate): push a script's commits through the agent's process

[#13461](https://github.com/macro-inc/macro/pull/13461), merged 2026-12-03.

## Symptom

A capability script could create a commit but its fetch or push failed to authenticate.

## Root cause

The script's sandbox did not expose the enrollment credentials needed by the checkout's Git helper. Git running in the agent process could access them.

## Fix

Route script fetch and push through `heartbeat.git` and the existing local agent relay in `remote.ts`. Restrict relayed commands to approved fetch and push operations and reject force-push or deletion of the primary branch.

## How it was found

Development traces recorded successful script commits followed by fast authentication failures on fetch.

## Prevention

`packages/teammate/behavior/capabilities/heartbeat/test/handlers.test.ts` and `remote.test.ts` cover relay handling and command restrictions.

## Prior art

None found.
