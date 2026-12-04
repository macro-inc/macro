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
source: backfilled
---

# fix(search): name channel message results by their channel

[#12515](https://github.com/macro-inc/macro/pull/12515), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Search titled every channel message row "Unknown Filename" for a user whose local cache had stopped answering, while the rows for the same channels showed their names. A message row took its channel's name only from the joined-channel directory, which the local cache fills; when the directory did not have the channel (a cold or failing cache, or an account with thousands of channels still backfilling) the mapper fell back to `blockNameToDefaultFile('channel')`, the default name of an unnamed document. Channel rows survived only because a channel-name hit carries the name in its highlight. Unified search sent message hits with ids but no channel name, so the client had nothing else to go on.

## Fix

Message hits now carry the channel's name the way call hits already do (`metadata.channel_name`): the search service resolves it on the server, and the web prefers the directory's name and falls back to the server's.

```
unified search page
  └─ enrich_channel_messages
       ├─ fetch_channel_enrichment        (history info + message deletion states, as before)
       └─ batch_resolve_channel_names     (one call per page, the page's distinct channel ids)
            → channel_name on every ChannelMessageSearchResponseItem

web mapper (channelMessage)
  directory name  ??  channel_name  ??  "Unknown channel"
```

`batch_resolve_channel_names` is the viewer-aware resolver that channel name search and call hits use, so a DM is named after the other person and an unnamed group chat after its other members, exactly as the channel's own row reads.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/soup/channel-message-search.test.ts`

## Prior art

_not recorded_
