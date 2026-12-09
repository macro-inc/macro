---
pr: 10548
title: "fix(sdk): refuse unknown task options and name the expected keys"
date: 2026-11-12
area: "sdk"
crates:
  - "sdk"
paths:
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/src/entities/tasks/namespace.ts"
  - "packages/sdk/src/entities/tasks/task.ts"
  - "packages/sdk/tests/tasks.test.ts"
severity: user-facing
source: enriched
---

# fix(sdk): refuse unknown task options and name the expected keys

[#10548](https://github.com/macro-inc/macro/pull/10548), merged 2026-11-12.

## Symptom

An agent's duplicate task search could fail when it provided create-task option names to `findSimilar`.

## Root cause

The task SDK ignored unknown option keys and forwarded the resulting search without a title.

## Fix

`task.ts` rejects unknown options for similarity search and creation and names the expected keys. Both methods validate their required title before sending requests.

## How it was found

_not recorded_

## Prevention

`packages/sdk/tests/tasks.test.ts` covers valid similarity requests and option rejection.

## Prior art

None found.
