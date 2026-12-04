---
pr: 10766
title: "fix(search): accept one- and two-character queries"
date: 2026-11-14
area: "search"
crates:
  - "models_search"
  - "opensearch_client"
  - "sdk"
  - "search_service"
  - "web"
paths:
  - "apps/web/src/features/channel/Calls/ChannelCallsTab.tsx"
  - "apps/web/src/features/channel/Channel/create-channel-find-bar.ts"
  - "apps/web/src/features/channels-view/channels-view.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/channel-discovery-source.ts"
  - "apps/web/src/features/channels-view/queries/channel-search-source.test.ts"
  - "apps/web/src/features/crm/browser-test/archive/picker-preview.tsx"
  - "apps/web/src/features/email-view/components/EmailEmptyState.tsx"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.ts"
  - "apps/web/src/features/next-soup/core/search-filters.ts"
  - "apps/web/src/features/next-soup/soup-view/create-search-state.test.ts"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
  - "apps/web/src/features/soup/search/create-search-state.test.ts"
  - "apps/web/src/features/universal-input/actions.test.ts"
  - "apps/web/src/features/universal-input/actions.ts"
  - "apps/web/src/features/universal-input/browser-test/fixture.tsx"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "apps/web/src/features/universal-input/queries/extracted-search.test.ts"
  - "apps/web/src/lib/core/internal/browser-test/property-user-adapters.tsx"
  - "apps/web/src/lib/queries/soup/search.test.tsx"
  - "apps/web/src/lib/queries/soup/search.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/unifiedSearchRequest.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "crates/models_search/src/unified.rs"
  - "crates/opensearch_client/src/search/unified/test.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/channel.rs"
  - "crates/search_service/src/api/search/simple.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/terms.rs"
  - "crates/search_service/src/api/search/terms/test.rs"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/search.md"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/specs/search.json"
severity: user-facing
source: enriched
---

# fix(search): accept one- and two-character queries

[#10766](https://github.com/macro-inc/macro/pull/10766), merged 2026-11-14.

## Symptom

One- and two-character queries returned no results in web search.

## Root cause

The frontend gated requests at three characters, and the unified and channel search endpoints rejected shorter terms.

## Fix

Remove the frontend minimum-length gate and permit nonempty short terms in the search service. Keep punctuation handling and use the normal search path across affected views.

## How it was found

_not recorded_

## Prevention

`search_service/src/api/search/terms/test.rs` and `opensearch_client/src/search/unified/test.rs` cover term and query behavior. `channel-search-source.test.ts` and `soup/search.test.tsx` cover client requests.

## Prior art

None found.
