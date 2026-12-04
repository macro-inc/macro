---
pr: 3735
title: "fix: task dup detection"
date: 2026-06-03
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-1c2963e1dca5cb84296b932a52c92e49805964e9b0226d00e60c38d04cc1554c.json"
  - "rust/cloud-storage/.sqlx/query-44ab35ac16518bff10aff07ec9a9998785d481f1b38b453e06bd97f971cd6338.json"
  - "rust/cloud-storage/.sqlx/query-758f208ea073a48e9be9919a0dce43648c19b5a092049b7cb0a6382e931371a1.json"
  - "rust/cloud-storage/.sqlx/query-9b7bc338faac59d4da4d6ccdc478ba67be32356a3b2b62660982ca8932a0d2f7.json"
  - "rust/cloud-storage/.sqlx/query-a08095da37e733b97cbf41aa897b8c8aa67cb2b1a52ab9c0ec4ce6a1afa2ffff.json"
  - "rust/cloud-storage/.sqlx/query-ae1b88cef7fd6cc6ef1c302a0f3a04d156d39f39abea24050e63caf56267898a.json"
  - "rust/cloud-storage/.sqlx/query-d35bd972bde3e682873d7088574ab3afced6278d25e630969724dd5837182f0c.json"
  - "rust/cloud-storage/.sqlx/query-d5a8891e255d0a4af3adc455b2c40e760225f73e874fb82f17b7997682e9a826.json"
  - "rust/cloud-storage/.sqlx/query-d990b4285faa94bcc23b8e4ebd3c433d0dd69045b66f7cf5952f1126115dec84.json"
  - "rust/cloud-storage/.sqlx/query-f04c859304822b052e31a56628de7ade7c72155fc232cb0ec08b543530d47758.json"
  - "rust/cloud-storage/.sqlx/query-f6bc8c7f62c44aa50928badd81140cddf46a772f8a638259541b05f006bd4c1c.json"
  - "rust/cloud-storage/.sqlx/query-faf5532927a794d4e40350f17e0633ba54b8185f1e6aeac32a8d1bfca35a43d3.json"
  - "rust/cloud-storage/.sqlx/query-fed750ca47b0b07b0220ebc66fbc970dbe397c91a94a6b7cae1c93e7e078fca5.json"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/Cargo.toml"
  - "rust/cloud-storage/document_storage_service/Cargo.toml"
  - "rust/cloud-storage/document_storage_service/src/bin/backfill_task_embeddings.rs"
  - "rust/cloud-storage/document_storage_service/src/config.rs"
  - "rust/cloud-storage/document_storage_service/src/main.rs"
  - "rust/cloud-storage/documents/src/inbound/axum_router.rs"
  - "rust/cloud-storage/documents/src/inbound/axum_router/task_duplicates.rs"
  - "rust/cloud-storage/embedding/.gitignore"
  - "rust/cloud-storage/embedding/Cargo.toml"
  - "rust/cloud-storage/embedding/src/embedding_provider/mod.rs"
  - "rust/cloud-storage/embedding/src/embedding_provider/openai.rs"
  - "rust/cloud-storage/embedding/src/entity/mod.rs"
  - "rust/cloud-storage/embedding/src/entity/task.rs"
  - "rust/cloud-storage/embedding/src/lib.rs"
  - "rust/cloud-storage/embedding/src/test.rs"
  - "rust/cloud-storage/lexical_client/src/parse_markdown.rs"
  - "rust/cloud-storage/macro_db_client/migrations/20260602152450_add_search_key_task_dedup.sql"
  - "rust/cloud-storage/task_dedup/Cargo.toml"
  - "rust/cloud-storage/task_dedup/src/bin/backfill_task_embeddings.rs"
  - "rust/cloud-storage/task_dedup/src/domain/models.rs"
  - "rust/cloud-storage/task_dedup/src/domain/ports.rs"
  - "rust/cloud-storage/task_dedup/src/domain/service.rs"
  - "rust/cloud-storage/task_dedup/src/domain/service/test.rs"
  - "rust/cloud-storage/task_dedup/src/lib.rs"
  - "rust/cloud-storage/task_dedup/src/outbound/embedding.rs"
  - "rust/cloud-storage/task_dedup/src/outbound/judge.rs"
  - "rust/cloud-storage/task_dedup/src/outbound/mod.rs"
  - "rust/cloud-storage/task_dedup/src/outbound/postgres.rs"
  - "rust/cloud-storage/task_dedup/src/outbound/postgres/test.rs"
  - "rust/cloud-storage/task_dedup/src/outbound/reranker.rs"
  - "rust/cloud-storage/task_dedup/tests/empty_task_embedding.rs"
severity: user-facing
source: enriched
---

# fix: task dup detection

[#3735](https://github.com/macro-inc/macro/pull/3735), merged 2026-06-03.

## Symptom

New tasks could miss duplicates among tasks that predated the embedding pipeline.

## Root cause

The live pipeline embedded on creation, so existing tasks needed a backfill before they could be matched.

## Fix

The task dedup changes introduce separate task and body vector stores and an `embedding` crate. `document_storage_service/src/main.rs` wires `PgTaskMatchRepo`, `PgTaskVectorDb`, and the shared embedder, and the backfill moves out of the old service binary.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3678](https://github.com/macro-inc/macro/pull/3678): Earlier fix to the same task deduplication pipeline.
