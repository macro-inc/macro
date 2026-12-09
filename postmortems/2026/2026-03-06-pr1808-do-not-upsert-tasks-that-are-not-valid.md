---
pr: 1808
title: "fix: do not upsert tasks that are not valid"
date: 2026-03-06
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/github/src/domain/service/sync/handle_comment.rs"
  - "rust/cloud-storage/github/src/domain/service/sync/handle_pr.rs"
  - "rust/cloud-storage/github/src/domain/service/sync/mod.rs"
  - "rust/cloud-storage/github/src/domain/service/sync/test.rs"
severity: user-facing
source: enriched
---

# fix: do not upsert tasks that are not valid

[#1808](https://github.com/macro-inc/macro/pull/1808), merged 2026-03-06.

## Symptom

Text that resembled a task reference could enter GitHub sync tracking even when it did not resolve to a task.

## Root cause

`handle_pr.rs` could upsert the raw extracted task IDs, and `handle_comment.rs` used raw IDs for deduplication before resolving them.

## Fix

Resolve references first in both webhook handlers. Return validated IDs from `resolve_tasks` and use them for deduplication and persistence, with an early return when none resolve.

## How it was found

_not recorded_

## Prevention

`false_positive_macro_prefix_ignored` in `github/src/domain/service/sync/test.rs` verifies that an unresolved prefix produces neither a PR comment nor a status update.

## Prior art

None found.
