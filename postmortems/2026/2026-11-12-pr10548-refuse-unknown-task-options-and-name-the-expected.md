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
source: backfilled
---

# fix(sdk): refuse unknown task options and name the expected keys

[#10548](https://github.com/macro-inc/macro/pull/10548), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Code-mode agents call `macro.tasks.findSimilar({ name, markdown })`, the shape `tasks.create` takes and the old direct tool used. `findSimilar` takes `{ title, body }`, so it dropped both keys and searched with no title. The call failed and the agent skipped its duplicate check before creating the task.

## Fix

- `tasks.findSimilar` and `tasks.create` refuse unknown keys with `rejectUnknownOptions`. The error names the keys each takes, e.g. `tasks.findSimilar does not take \`name\`, \`markdown\`; its options are \`title\`, \`body\`.`
- Both refuse a missing or blank title (`title` for `findSimilar`, `name` for `create`) before sending a request.
- `findSimilar`'s doc says it takes `title` and `body`, not `create`'s `name` and `markdown`.
- Behaviour change: a blank `name` used to create an untitled task, and a blank `title` used to search on nothing; both now throw before any request. A call with no options object throws a `MacroError` naming the expected shape instead of a `TypeError`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/tests/tasks.test.ts`

## Prior art

_not recorded_
