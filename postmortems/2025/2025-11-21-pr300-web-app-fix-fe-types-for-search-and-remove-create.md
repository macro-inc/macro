---
pr: 300
title: "fix(web-app) fix fe types for search and remove create blank docx"
date: 2025-11-21
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/command/useSearchItems.ts"
  - "js/app/packages/core/component/AI/component/tool/UnifiedSearch.tsx"
  - "js/app/packages/macro-entity/src/queries/search.ts"
  - "js/app/packages/service-search/generated/models/channelSearchResponseItem.ts"
  - "js/app/packages/service-search/generated/models/channelSearchResult.ts"
  - "js/app/packages/service-search/generated/models/channelSearchResultScore.ts"
  - "js/app/packages/service-search/generated/models/chatMessageSearchResult.ts"
  - "js/app/packages/service-search/generated/models/chatMessageSearchResultScore.ts"
  - "js/app/packages/service-search/generated/models/documentSearchResult.ts"
  - "js/app/packages/service-search/generated/models/documentSearchResultScore.ts"
  - "js/app/packages/service-search/generated/models/emailSearchResult.ts"
  - "js/app/packages/service-search/generated/models/emailSearchResultScore.ts"
  - "js/app/packages/service-search/generated/models/index.ts"
  - "js/app/packages/service-search/generated/models/projectSearchResult.ts"
  - "js/app/packages/service-search/generated/models/projectSearchResultScore.ts"
  - "js/app/packages/service-search/generated/models/simpleChannelSearchReponseBaseItem.ts"
  - "js/app/packages/service-search/generated/models/simpleChannelSearchReponseBaseItemTimestampSeconds.ts"
  - "js/app/packages/service-search/openapi.json"
  - "js/app/packages/service-storage/client.ts"
  - "js/app/packages/service-storage/generated/schemas/createBlankDocxRequest.ts"
  - "js/app/packages/service-storage/generated/schemas/createBlankDocxRequestProjectId.ts"
  - "js/app/packages/service-storage/generated/schemas/index.ts"
  - "js/app/packages/service-storage/generated/zod.ts"
  - "js/app/packages/service-storage/openapi.json"
  - "js/app/packages/service-storage/service.ts"
severity: user-facing
source: enriched
---

# fix(web-app) fix fe types for search and remove create blank docx

[#300](https://github.com/macro-inc/macro/pull/300), merged 2025-11-21.

## Symptom

_not recorded_

## Root cause

Frontend channel search consumers still used `channel_name` or `name` from responses that no longer supplied channel names. The storage client and service definitions also exposed the blank DOCX endpoint.

## Fix

`useSearchItems.ts` uses an empty name for channel hits, `UnifiedSearch.tsx` uses a generic channel label, and `queries/search.ts` reads the name from channel metadata when present. The search API spec and generated models update the response fields and score types. The storage client, service definition, and generated schemas drop `createBlankDocx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
