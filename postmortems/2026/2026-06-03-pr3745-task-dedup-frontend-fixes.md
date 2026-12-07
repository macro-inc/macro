---
pr: 3745
title: "fix: task dedup frontend fixes"
date: 2026-06-03
area: "repo"
crates: []
paths:
  - "js/app/packages/block-md/component/ComposeTask.tsx"
  - "js/app/packages/block-md/component/TaskDuplicateList.tsx"
  - "js/app/packages/block-md/util/taskComposerStorage.ts"
  - "js/app/packages/queries/storage/task-duplicates.ts"
  - "js/bun.lock"
severity: user-facing
source: enriched
---

# fix: task dedup frontend fixes

[#3745](https://github.com/macro-inc/macro/pull/3745), merged 2026-06-03.

## Symptom

Task similarity search did not run when a draft had body text but lacked a sufficiently long title.

## Root cause

In `queries/storage/task-duplicates.ts`, the query's enabled condition only checked a minimum title length. `ComposeTask.tsx` also persisted returned matches as draft state.

## Fix

Enable the query for a nonempty title or Markdown body and stop storing search results with the draft. Render matches using the renamed `TaskDuplicateList.tsx` component.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
