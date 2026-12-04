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
source: backfilled
---

# fix(search): interleave channel message hits by their own recency in unified search

[#4873](https://github.com/macro-inc/macro/pull/4873), merged 2026-07-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Unified `/search` previously grouped all of a channel's message hits into one item sorted by its newest hit, so every match from a recently-active channel rendered as one contiguous block at the top of the Search view. It now returns one `channelMessage` item per matching message, timestamped by the message itself, so channel hits interleave with other results by true recency. `/search/channel` (the in-channel find-bar) keeps its grouped shape.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts`

## Prior art

_not recorded_
