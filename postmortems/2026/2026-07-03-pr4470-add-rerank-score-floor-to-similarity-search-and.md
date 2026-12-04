---
pr: 4470
title: "fix(tasks): add rerank-score floor to similarity search and exclude closed tasks from dedup"
date: 2026-07-03
area: "tasks"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-22e9d18b3a97f5cacbb79562837bb6e5793ea6e38a02428571e2add8296e6a9c.json"
  - "rust/cloud-storage/.sqlx/query-e02aed5de18227559d2e0281cd08eca41eb05aa92a250e63823e135bee988bd5.json"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/task_dedup/Cargo.toml"
  - "rust/cloud-storage/task_dedup/src/domain/service.rs"
  - "rust/cloud-storage/task_dedup/src/domain/service/test.rs"
  - "rust/cloud-storage/task_dedup/src/outbound/postgres.rs"
  - "rust/cloud-storage/task_dedup/src/outbound/postgres/test.rs"
  - "rust/cloud-storage/task_dedup/tests/eval/cases/eval_recall_at_k.rs"
  - "rust/cloud-storage/task_dedup/tests/eval/cases/eval_retrieval_recall.rs"
  - "rust/cloud-storage/task_dedup/tests/eval/cases/eval_similarity_rerank_floor.rs"
  - "rust/cloud-storage/task_dedup/tests/eval/util/harness.rs"
severity: user-facing
source: enriched
---

# fix(tasks): add rerank-score floor to similarity search and exclude closed tasks from dedup

[#4470](https://github.com/macro-inc/macro/pull/4470), merged 2026-07-03.

## Symptom

Similarity search could return low-relevance matches or completed and canceled tasks. Those inactive tasks could also appear in the active-duplicates list.

## Root cause

The draft similarity path had no judge or minimum rerank score, and task eligibility did not exclude those statuses.

## Fix

`task_dedup/src/domain/service.rs` adds a default rerank score floor of `0.05`. The candidate and active-duplicate queries also exclude completed and canceled tasks.

## How it was found

An evaluation swept score floors against the labeled duplicate corpus and checked recall.

## Prevention

`task_dedup/tests/eval/cases/eval_similarity_rerank_floor.rs` checks recall at the score floor. The domain service and Postgres tests under `task_dedup/src/` cover the search and eligibility changes.

## Prior art

- [#3678](https://github.com/macro-inc/macro/pull/3678): Earlier fix in task deduplication.
- [#3735](https://github.com/macro-inc/macro/pull/3735): Earlier fix to duplicate-task detection.
- [#4450](https://github.com/macro-inc/macro/pull/4450): Earlier task deduplication fix in the same service.
