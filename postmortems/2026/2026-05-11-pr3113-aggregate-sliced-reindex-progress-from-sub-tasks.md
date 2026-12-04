---
pr: 3113
title: "fix(search): aggregate sliced reindex progress from sub-tasks"
date: 2026-05-11
area: "search"
crates: []
paths:
  - "infra/stacks/opensearch/helpers/scripts/reindex_with_alias_swap.ts"
severity: internal
source: backfilled
---

# fix(search): aggregate sliced reindex progress from sub-tasks

[#3113](https://github.com/macro-inc/macro/pull/3113), merged 2026-05-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The reindex script's progress meter printed `0/0 (?)` on every poll during sliced reindex (i.e. every production run, since `slices=auto` is the default) — OpenSearch keeps the parent task's `status` empty while the per-shard sub-tasks carry the real numbers, and `running_time_in_nanos` lives on the task itself rather than under `status`. The fix queries `tasks.list({parent_task_id})` each poll, sums `total/created/updated/conflicts` across the children, and falls back to the parent's status when there are no children (non-sliced case).

Discovered while running the prod migration today: the reindex was making real progress but the script kept saying `[0s] 0/0 (?)`. Confirmed by hitting the OpenSearch task API directly. Existing 7 unit tests still pass; this is a wiring change in the polling path so it doesn't introduce new branches that warrant another test.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
