---
pr: 663
title: "fix(opensearch_client): error on invalid query creation"
date: 2025-12-16
area: "opensearch_client"
crates: []
paths:
  - "rust/cloud-storage/opensearch_client/src/error.rs"
  - "rust/cloud-storage/opensearch_client/src/search/builder.rs"
  - "rust/cloud-storage/opensearch_client/src/search/builder/test.rs"
severity: user-facing
source: enriched
---

# fix(opensearch_client): error on invalid query creation

[#663](https://github.com/macro-inc/macro/pull/663), merged 2025-12-16.

## Symptom

An IDs-only search with an empty ID list produced an invalid OpenSearch query.

## Root cause

`SearchQueryBuilder` allowed an empty list with `ids_only` enabled, although the query required a matching ID.

## Fix

The builder returns `EmptyIdsWithIdsOnly` with the entity index. An empty list still works with IDs-only mode disabled.

## How it was found

_not recorded_

## Prevention

`test_build_content_and_name_query_empty_ids` in `rust/cloud-storage/opensearch_client/src/search/builder/test.rs` covers both settings.

## Prior art

None found.
