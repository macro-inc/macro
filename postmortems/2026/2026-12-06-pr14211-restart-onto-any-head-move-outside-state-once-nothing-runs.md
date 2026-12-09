---
pr: 14211
title: "fix(teammate): restart onto any HEAD move outside state once nothing runs"
date: 2026-12-06
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/heartbeat/idle-restart.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/commit.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/context.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/live.ts"
  - "packages/teammate/behavior/index.ts"
  - "postmortems/2026/2026-12-06-pr14211-restart-onto-any-head-move-outside-state-once-nothing-runs.md"
severity: internal
source: written
---

# fix(teammate): restart onto any HEAD move outside state once nothing runs

[#14211](https://github.com/macro-inc/macro/pull/14211).

## Symptom

A dev teammate refused every runtime update with
`liveBehaviorDiffersFromHead`, release after release.

## Root cause

The guest's runtime updater refuses while the agent's HEAD differs from the
revision it booted (`boot-head`) outside `state/`. Only two paths recorded a
pending restart through the heartbeat's `restartPending`: a landing, and an
answer to a brain migration (#14145). Other moves of HEAD did not: the agent's
own commit of its code, `AGENT.md` or settings, and the owner's commits that
a heartbeat commit's pull fast-forwards or replays into the live checkout. The
agent kept running its boot revision, so the updater kept refusing.

## Fix

After each heartbeat commit in the agent's process (the committer's batches
and the tick's sync commit), with the git lock still held, the heartbeat
compares HEAD with the HEAD the process booted on, using the updater's own
diff (`.` excluding `state`). When they differ, it records the restart onto
HEAD as pending through `restartPending`, and the idle-restart pass restarts
once nothing runs. A HEAD already pending is not written again, a move only
under `state/` records nothing, and uncommitted changes are left alone. Each
check is an `agent.restart.head_move` span whose outcome is a class.

## How it was found

The refusal reason named the behavior comparison. HEAD had moved past the boot
revision through commits that were neither landings nor migration answers.

## Prevention

Tests reproduce the updater's comparison for the agent's own commit, a pulled
owner commit, a commit only under `state/`, and a restart already pending. The
check runs on HEAD rather than on each path that moves it, so a new path that
commits outside `state/` is covered without its own hook.

## Prior art

#14145 did the same for brain-migration answers. Landings already recorded a
pending restart (`heartbeat/land.ts`, `idle-restart.ts`).
