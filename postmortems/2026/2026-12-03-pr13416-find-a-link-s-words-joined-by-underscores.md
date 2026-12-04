---
pr: 13416
title: "fix(search): find a link's words joined by underscores"
date: 2026-12-03
area: "search"
crates:
  - "docs"
  - "opensearch_client"
  - "search_processing_service"
paths:
  - "apps/docs/product/search.mdx"
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/src/search/channels.rs"
  - "crates/opensearch_client/src/search/model.rs"
  - "crates/opensearch_client/src/search/model/test.rs"
  - "crates/opensearch_client/src/search/query.rs"
  - "crates/opensearch_client/src/search/query/test.rs"
  - "crates/opensearch_client/src/upsert/channel_message.rs"
  - "crates/opensearch_client/src/upsert/channel_message/test.rs"
  - "crates/opensearch_client/tests/content_search/channel_links.rs"
  - "docs/agent-guide/search.md"
  - "infra/stacks/opensearch/helpers/README.md"
  - "infra/stacks/opensearch/helpers/scripts/create_indices.ts"
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/src/parsers/message_links/test.rs"
severity: user-facing
source: enriched
---

# fix(search): find a link's words joined by underscores

[#13416](https://github.com/macro-inc/macro/pull/13416), merged 2026-12-03.

## Symptom

Channel search could find a link by the whole underscore-joined term but miss individual
words within it.

## Root cause

OpenSearch's link analyzer kept underscores inside tokens, and `link_query` likewise
treated the joined term as one word.

## Fix

`crates/opensearch_client/src/search/channels.rs` encodes link underscores as a
separator that the existing analyzer splits. `search/query.rs` supports split terms and
retains matches for previously indexed joined tokens, and `search/model.rs` restores
underscores in highlights.

## How it was found

_not recorded_

## Prevention

`crates/opensearch_client/src/search/query/test.rs` and `search/model/test.rs` cover
matching and highlight restoration. `src/upsert/channel_message/test.rs` and
`tests/content_search/channel_links.rs` cover indexed links.

## Prior art

None found.
