---
pr: 13846
title: "fix(teammate): tell the owner about a migration bin/agent applied, and trace the call"
date: 2026-12-04
area: "teammate"
crates:
  - "teammate"
paths:
  - "docs/design/brain-migrations.md"
  - "packages/teammate/behavior/agent/pi/index.ts"
  - "packages/teammate/behavior/capabilities/migrations/config.ts"
  - "packages/teammate/behavior/capabilities/migrations/context.ts"
  - "packages/teammate/behavior/capabilities/migrations/index.ts"
  - "packages/teammate/behavior/capabilities/migrations/tell.ts"
  - "packages/teammate/behavior/capabilities/migrations/test/decide.test.ts"
  - "packages/teammate/behavior/capabilities/migrations/test/tell.test.ts"
  - "packages/teammate/behavior/events/handlers/migrations.ts"
  - "packages/teammate/commands.ts"
  - "packages/teammate/index.ts"
severity: user-facing
source: written
---

# fix(teammate): tell the owner about a migration bin/agent applied, and trace the call

[#13846](https://github.com/macro-inc/macro/pull/13846), merged 2026-12-04.

## Symptom

A teammate applied migration 04 on its own, and its owner got no DM; no
`agent.migration.apply` span showed in the trace of the wake that did it.

## Root cause

The wake ran `bin/agent applyMigration` from its shell, a process of its
own. #13789 held the owner DM in that process's memory, behind a timer, and
the process exited before it fired. The tool host's environment carried no
telemetry endpoint, so that process exported no spans either.

## Fix

Answers go into an outbox file under the run state that every process of the
agent shares; the agent's process sends it when the migrations wake ends and
at each migrations check. The tool host gets the telemetry environment and
the wake's traceparent, and `bin/agent <function>` runs under it.

## How it was found

Checking the first live run of a migration on a dev teammate: the wake's
trace had no apply span and the owner had no DM.

## Prevention

`decide.test.ts` applies through a second telling instance, as a separate
process would, and expects the DM from the agent's process.

## Prior art

[#13789](https://github.com/macro-inc/macro/pull/13789) added the owner DM;
this completes it for answers made outside the agent's process.
