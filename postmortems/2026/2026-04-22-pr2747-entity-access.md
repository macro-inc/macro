---
pr: 2747
title: "fix entity access"
date: 2026-04-22
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/entity_access/.sqlx/query-2cbc42ba5738de1d3d5c0f16306cf0daaab7ccca3618ff516bdbf2efda3077e5.json"
  - "rust/cloud-storage/entity_access/.sqlx/query-357682d4dddfaa980129c516f38c4176352fa9b44242cdd5abe8b4ee18a62f8e.json"
  - "rust/cloud-storage/entity_access/.sqlx/query-3f5df39d7ee978e92a94f3e9c1d6f12e812b89f46a7a40cb0d4b0ff8397b1b2f.json"
  - "rust/cloud-storage/entity_access/.sqlx/query-775a3c1e4a6365516cc07a60cdfe1913f1fa8606bdb384b8e697cb5c723cf40b.json"
  - "rust/cloud-storage/entity_access/.sqlx/query-a3637a7a136eefc6bf21f28a9ae693dd3ab1eb8b4f310528a43e630e233446cb.json"
  - "rust/cloud-storage/entity_access/.sqlx/query-d7689899580f3928cca462a572058dd54f85dc6082f369fbecb2afa873fda66b.json"
  - "rust/cloud-storage/entity_access/src/outbound/pg_access_repo/queries/call_access/mod.rs"
  - "rust/cloud-storage/entity_access/src/outbound/pg_access_repo/queries/chat_access.rs"
  - "rust/cloud-storage/entity_access/src/outbound/pg_access_repo/queries/document_access.rs"
  - "rust/cloud-storage/entity_access/src/outbound/pg_access_repo/queries/mod.rs"
  - "rust/cloud-storage/entity_access/src/outbound/pg_access_repo/queries/project_access.rs"
  - "rust/cloud-storage/entity_access/src/outbound/pg_access_repo/queries/thread_access.rs"
severity: user-facing
source: enriched
---

# fix entity access

[#2747](https://github.com/macro-inc/macro/pull/2747), merged 2026-04-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Cast the public access level to text in the call, chat, and document queries under `rust/cloud-storage/entity_access/src/outbound/pg_access_repo/queries/`. Alias the derived access subqueries as `combined_access`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
