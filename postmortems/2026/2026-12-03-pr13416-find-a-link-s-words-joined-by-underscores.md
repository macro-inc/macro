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
source: backfilled
---

# fix(search): find a link's words joined by underscores

[#13416](https://github.com/macro-inc/macro/pull/13416), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A channel message that shares a link such as `https://en.wikipedia.org/wiki/Solar_System` was found by `solar_system` but not by `system`, `solar system` or `sys`. The `links` field uses the built-in `pattern` analyzer, which splits at every character that is not a word character, and `_` counts as one: the link was the tokens `https`, `en`, `wikipedia`, `org`, `wiki`, `solar_system`. `link_query` kept `_` inside a word too, and every term must match, so no word joined by underscores matched on its own. The same goes for file names in links (`board_deck_q3.docx`) and snake_case paths.

## Fix

```
link as written ──► upsert writes `_` as U+FF3F ──► pattern ─► https, en, wikipedia, org, wiki, solar, system
term "system"         ─► prefix on links: matches
term "solar_system"   ─► phrase prefix "solar system" (new form) OR prefix "solar_system" (form indexed before)
links highlight       ─► U+FF3F turned back into `_`: https://en.wikipedia.org/wiki/Solar_<em>System</em>
```

The index already splits at U+FF3F (fullwidth low line), as at any non-ASCII character, so the change needs no mapping, no analysis settings, no index close and no reindex.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/opensearch_client/tests/content_search/channel_links.rs`

## Prior art

_not recorded_
