---
pr: 3362
title: "fix(github): do not auto-close task if PR is closed"
date: 2026-05-19
area: "github"
crates: []
paths:
  - "rust/cloud-storage/github/src/domain/models/sync.rs"
  - "rust/cloud-storage/github/src/domain/service/sync/handle_pr.rs"
  - "rust/cloud-storage/github/src/domain/service/sync/test.rs"
severity: user-facing
source: enriched
---

# fix(github): do not auto-close task if PR is closed

[#3362](https://github.com/macro-inc/macro/pull/3362), merged 2026-05-19.

## Symptom

Closing a pull request without merging automatically canceled its associated tasks.

## Root cause

`ValidatedGithubWebhookEvent` and the close handler in `handle_pr.rs` mapped an unmerged close to `Canceled`.

## Fix

Set the unmerged status to `Not Started` in both paths. Keep the merged status as `Completed`.

## How it was found

_not recorded_

## Prevention

`github/src/domain/service/sync/test.rs` updates `pr_closed_without_merge_sets_task_status_todo` and adds `pr_closed_without_merge_sets_previously_tracked_task_status_todo`.

## Prior art

None found.
