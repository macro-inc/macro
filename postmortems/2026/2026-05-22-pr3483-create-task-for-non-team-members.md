---
pr: 3483
title: "fix(task): create task for non-team members"
date: 2026-05-22
area: "task"
crates: []
paths:
  - "rust/cloud-storage/documents/src/domain/create/mod.rs"
  - "rust/cloud-storage/documents/src/domain/ports/create/mod.rs"
  - "rust/cloud-storage/documents/src/domain/ports/mod.rs"
  - "rust/cloud-storage/documents/src/domain/service.rs"
  - "rust/cloud-storage/github/src/domain/service/sync/test.rs"
severity: user-facing
source: enriched
---

# fix(task): create task for non-team members

[#3483](https://github.com/macro-inc/macro/pull/3483), merged 2026-05-22.

## Symptom

Users without a team could receive a `teamId is required` error when creating a task.

## Root cause

The documents create flow called `resolve_task_team_id` for every task, forcing an inferred team when the caller omitted it.

## Fix

Pass the optional team ID through in `documents/src/domain/create/mod.rs`. Remove the required team resolver from the document service and its ports.

## How it was found

_not recorded_

## Prevention

Update the document service stub in `github/src/domain/service/sync/test.rs` for the removed method.

## Prior art

None found.
