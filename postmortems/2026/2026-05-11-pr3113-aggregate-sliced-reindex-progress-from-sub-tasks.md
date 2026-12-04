---
pr: 3113
title: "fix(search): aggregate sliced reindex progress from sub-tasks"
date: 2026-05-11
area: "search"
crates: []
paths:
  - "infra/stacks/opensearch/helpers/scripts/reindex_with_alias_swap.ts"
severity: internal
source: enriched
---

# fix(search): aggregate sliced reindex progress from sub-tasks

[#3113](https://github.com/macro-inc/macro/pull/3113), merged 2026-05-11.

## Symptom

The reindex script reported `0/0 (?)` throughout sliced reindex runs even as documents were copied.

## Root cause

`waitForTask` read progress from the parent task's `status`, but slices keep their counts in child tasks. The polling code also looked for elapsed time under `status` instead of on the task.

## Fix

`reindex_with_alias_swap.ts` lists child tasks per poll and sums their totals, creates, updates, and conflicts. It uses the parent status for an unsliced task and reads elapsed time from the task node.

## How it was found

The progress discrepancy appeared during a migration and was confirmed by querying the OpenSearch task API.

## Prevention

No new regression test added.

## Prior art

None found.
