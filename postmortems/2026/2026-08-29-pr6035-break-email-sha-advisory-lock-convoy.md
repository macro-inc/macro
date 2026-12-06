---
pr: 6035
title: "fix(documents): break email-sha advisory lock convoy"
date: 2026-08-29
area: "documents"
crates:
  - "documents"
  - "macro_db_client"
paths:
  - ".sqlx/query-1a543ca6772d6aeb55973a1569dde96d386117e25e82f2b2497249eaa08e0515.json"
  - ".sqlx/query-5a9a8adfb252636418fcf651c15161fc20de39e58275ad8df06acee434b26cde.json"
  - ".sqlx/query-8272b8f2a5392c9b47c7f806a68a95ea66a862a2c61e79f118400683c1882e2f.json"
  - "crates/documents/src/domain/ports.rs"
  - "crates/documents/src/outbound/pg_document_repo.rs"
  - "crates/documents/src/outbound/pg_document_repo/create.rs"
  - "crates/documents/src/outbound/pg_document_repo/tests.rs"
  - "crates/macro_db_client/migrations/20260829020240_document_instance_sha_index.sql"
  - "crates/macro_db_client/migrations/20260829020258_document_instance_document_id_created_at_index.sql"
severity: user-facing
source: enriched
---

# fix(documents): break email-sha advisory lock convoy

[#6035](https://github.com/macro-inc/macro/pull/6035), merged 2026-08-29.

## Symptom

Concurrent email attachment imports could wait on one another for seconds, with recent p95 around 13.6 seconds.

## Root cause

`PgDocumentRepo` held the owner-and-hash advisory lock while scanning the owner's live documents and through insertion on a miss.

## Fix

Probe attachment hash matches first, then verify the owner, live email link, and latest instance. Reuse existing matches outside the advisory lock and serialize only possible first-time inserts. Add concurrent indexes for the hash and latest-instance lookups.

## How it was found

Database lock waits and traces showed around 11 seconds before insertion in sampled imports.

## Prevention

Added a latest-instance hash reuse case in `documents/src/outbound/pg_document_repo/tests.rs`.

## Prior art

None found.
