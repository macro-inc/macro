---
pr: 7829
title: "fix(search): restore channel message snippets"
date: 2026-10-22
area: "search"
crates:
  - "opensearch_client"
paths:
  - "crates/opensearch_client/src/search/builder.rs"
  - "crates/opensearch_client/src/search/channels.rs"
  - "crates/opensearch_client/src/search/channels/test.rs"
  - "crates/opensearch_client/src/search/query.rs"
  - "crates/opensearch_client/src/search/unified/test.rs"
  - "crates/opensearch_client/src/upsert/channel_message/test.rs"
  - "infra/stacks/opensearch/helpers/README.md"
  - "infra/stacks/opensearch/helpers/scripts/add_imported_author.test.ts"
  - "infra/stacks/opensearch/helpers/scripts/add_imported_author.ts"
  - "infra/stacks/opensearch/helpers/scripts/create_indices.test.ts"
  - "infra/stacks/opensearch/helpers/scripts/create_indices.ts"
severity: user-facing
source: backfilled
---

# fix(search): restore channel message snippets

[#7829](https://github.com/macro-inc/macro/pull/7829), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Restore channel message snippets by searching `imported_author` directly and removing its `copy_to: content` mapping. Preserve imported-author search, mixed author/body queries, and channel access filters.

Rollout: deploy the search change, then run `DRY_RUN=false bun scripts/add_imported_author.ts` from `infra/stacks/opensearch/helpers` against the target cluster. Existing snippets recover without a reindex.

Validated with Rust unit/doctests, live OpenSearch regression coverage, mapping tests, browser search and reply navigation, and `just check`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `infra/stacks/opensearch/helpers/scripts/add_imported_author.test.ts`
- `infra/stacks/opensearch/helpers/scripts/create_indices.test.ts`

## Prior art

_not recorded_
