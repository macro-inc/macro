---
pr: 14145
title: "fix(teammate): restart onto a brain migration's answer once nothing runs"
date: 2026-12-05
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/migrations/decide.ts"
  - "packages/teammate/behavior/capabilities/migrations/context.ts"
  - "packages/teammate/behavior/capabilities/migrations/index.ts"
  - "packages/teammate/behavior/index.ts"
  - "postmortems/2026/2026-12-05-pr14145-restart-onto-a-brain-migration-s-answer-once-nothing-runs.md"
severity: internal
source: written
---

# fix(teammate): restart onto a brain migration's answer once nothing runs

[#14145](https://github.com/macro-inc/macro/pull/14145).

## Symptom

New dev teammates never took a runtime release from their channel: every
update was refused about half a second in, before any download, release after
release, while an older teammate on the same image applied them.

## Root cause

At boot a teammate answers the brain migrations its runtime carries, and each
answer commits outside `state/` (the change and its record in `.migrations/`).
Unlike a landing, an answer did not record a pending restart, so the agent kept
running the revision it booted on. The guest's runtime updater refuses while
the running behavior differs from HEAD outside `state/`, and only an applied
update or another restart would have restarted the agent. The older teammate
had been restarted by an image change after its last migration, so nothing
differed there.

## Fix

An answer that moves HEAD records the restart as pending through the
heartbeat's `restartPending`, as a landing does; the agent restarts once
nothing runs. Answers say `restarting`, and the migration spans record
`agent.migration.restart_pending`.

## How it was found

The refused updates carried no reason, because the images predated the
updater's reason line. Reimaging gave the same refusals right after migration
07 was applied at boot; redelivering the agent's environment restarted it, and
the next channel pass applied the release on both computers. The updater's
checks then narrowed it to the behavior comparison.

## Prevention

The test reproduces the updater's comparison after an answer and shows the
restart clearing it. Any other code path that commits outside `state/` from the
agent's own process should record a pending restart the same way.

## Prior art

Landings already record a pending restart (`heartbeat/land.ts`,
`idle-restart.ts`).
