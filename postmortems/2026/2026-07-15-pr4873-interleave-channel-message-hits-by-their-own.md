---
pr: 4873
title: "fix(search): interleave channel message hits by their own recency in unified search"
date: 2026-07-15
area: "search"
crates:
  - "ai_tools"
  - "models_search"
  - "search_service"
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/channelMessageSearchResponseItem.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/channelMessageSearchResponseItemDeletedAt.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/channelMessageSearchResponseItemOwnerId.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/channelMessageSearchResponseItemScore.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/channelMessageSearchResponseItemThreadId.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/index.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/unifiedSearchResponseItemOneOfOnezero.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/unifiedSearchResponseItemOneOfOnezeroAllOfType.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "crates/ai_tools/src/search/search_service/types.rs"
  - "crates/models_search/src/channel.rs"
  - "crates/models_search/src/unified.rs"
  - "crates/search_service/src/api/search/channel.rs"
  - "crates/search_service/src/api/search/channel/test.rs"
  - "crates/search_service/src/api/search/enrich.rs"
  - "crates/search_service/src/api/search/unified/test.rs"
severity: user-facing
source: enriched
---

# fix(search): interleave channel message hits by their own recency in unified search

[#4873](https://github.com/macro-inc/macro/pull/4873), merged 2026-07-15.

## Symptom

Unified Search displayed a channel's matching messages as one block ranked by the newest hit in that channel.

## Root cause

`UnifiedSearchResponseItem::Channel` grouped matching messages by channel and used the maximum hit timestamp for sorting.

## Fix

`models_search/src/channel.rs` adds a per-message result shape, and unified search uses each matching message's own timestamp. The web cache keys each result by channel and message ID. The in-channel search endpoint keeps its grouped response.

## How it was found

_not recorded_

## Prevention

`crates/search_service/src/api/search/channel/test.rs`, `crates/search_service/src/api/search/unified/test.rs`, and `apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts` update coverage for channel search and per-message cache entries.

## Prior art

None found.
