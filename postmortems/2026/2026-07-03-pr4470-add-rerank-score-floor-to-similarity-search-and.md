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
source: backfilled
---

# fix(tasks): add rerank-score floor to similarity search and exclude closed tasks from dedup

[#4470](https://github.com/macro-inc/macro/pull/4470), merged 2026-07-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Similarity search now floors results on the reranker's relevance score (0.05, chosen by a new eval that reranks the labeled corpus with the production Cohere model and gates 100% recall), and completed/canceled tasks are excluded from both similarity-search candidates and the active-duplicates list.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/task_dedup/tests/eval/cases/eval_recall_at_k.rs`
- `rust/cloud-storage/task_dedup/tests/eval/cases/eval_retrieval_recall.rs`
- `rust/cloud-storage/task_dedup/tests/eval/cases/eval_similarity_rerank_floor.rs`
- `rust/cloud-storage/task_dedup/tests/eval/util/harness.rs`

## Prior art

_not recorded_
