---
pr: 12515
title: "fix(search): name channel message results by their channel"
date: 2026-11-30
area: "search"
crates:
  - "models_search"
  - "sdk"
  - "search_freshness_probe"
  - "search_service"
  - "web"
paths:
  - "apps/web/src/features/channel/group-chat-name.ts"
  - "apps/web/src/features/entity/utils/channel-thread-name.ts"
  - "apps/web/src/lib/queries/soup/channel-message-search.test.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/channelMessageSearchResponseItem.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/channelMessageSearchResponseItemChannelName.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/index.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "crates/models_search/src/channel.rs"
  - "crates/search_service/src/api/search/channel.rs"
  - "crates/search_service/src/api/search/channel/test.rs"
  - "crates/search_service/src/api/search/unified/test.rs"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/specs/search.json"
  - "services/search_freshness_probe/src/outbound/search/test.rs"
severity: user-facing
source: enriched
---

# fix(search): name channel message results by their channel

[#12515](https://github.com/macro-inc/macro/pull/12515), merged 2026-11-30.

## Symptom

Channel message search results could display Unknown Filename when the local channel directory was cold or unavailable.

## Root cause

Message hits lacked the channel name. The mapper relied on the joined-channel directory and fell back to a document-style default.

## Fix

Include `channel_name` in search hit metadata and consume it in `transform-utils.ts`. Use `UNKNOWN_CHANNEL_NAME` as the channel-specific fallback.

## How it was found

The PR body records the bad titles when the local cache stopped answering.

## Prevention

`channel-message-search.test.ts` covers mapper fallback, and search service channel tests verify the new metadata.

## Prior art

None found.
