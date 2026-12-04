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
source: enriched
---

# fix(search): restore channel message snippets

[#7829](https://github.com/macro-inc/macro/pull/7829), merged 2026-10-22.

## Symptom

Channel search results could omit body snippets, including for messages without an imported author.

## Root cause

The OpenSearch `imported_author` mapping copied author terms into `content`, which interfered with body highlighting.

## Fix

`search/channels.rs` searches `content` and `imported_author` directly while retaining `content` as the highlight field. The index mapping and update helper remove the `copy_to` mapping.

## How it was found

_not recorded_

## Prevention

`crates/opensearch_client/src/search/channels/test.rs` and `search/unified/test.rs` cover search behavior. The mapping scripts' `add_imported_author.test.ts` and `create_indices.test.ts` cover the index changes.

## Prior art

None found.
