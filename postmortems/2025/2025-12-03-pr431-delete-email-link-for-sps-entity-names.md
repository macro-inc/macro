---
pr: 431
title: "fix(sps): delete email link for SPS entity names"
date: 2025-12-03
area: "sps"
crates: []
paths:
  - "rust/cloud-storage/opensearch_client/src/delete/name.rs"
  - "rust/cloud-storage/opensearch_client/src/name.rs"
  - "rust/cloud-storage/search_processing_service/src/process/email/remove.rs"
severity: user-facing
source: enriched
---

# fix(sps): delete email link for SPS entity names

[#431](https://github.com/macro-inc/macro/pull/431), merged 2025-12-03.

## Symptom

Disconnecting email removed non-email entity names from the user's search index.

## Root cause

The email unlink handler in `search_processing_service/src/process/email/remove.rs` called `delete_entities_for_user`, whose scope covered every entity type.

## Fix

The handler now calls `delete_entities_for_user_by_entity_type` with `SearchEntityType::Emails`. The new OpenSearch delete in `opensearch_client/src/delete/name.rs` scopes the operation to the user and the entity type.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
