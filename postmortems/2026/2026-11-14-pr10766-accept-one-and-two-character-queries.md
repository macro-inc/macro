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
source: backfilled
---

# fix(search): accept one- and two-character queries

[#10766](https://github.com/macro-inc/macro/pull/10766), merged 2026-11-14.

## Symptom

_not recorded_

## Root cause

Searching a short word such as `pr` returned nothing: the web app never sent a query under three characters, and the unified and channel search endpoints rejected one. The limit predates the repository's history, so its reason is not recorded; the likely one is the fear that a short query is expensive.

It is not. The requests the product builds for one- and two-character queries were run read-only against the dev index for one test account and against a private index seeded to 1.5M index documents (median `took` of five runs, request cache off):

| query | dev, all types, name + content | dev, slowest single type | seeded documents, content |
| --- | --- | --- | --- |
| `a` | 99 ms, 89,966 matches | 70 ms | 73 ms, 6,616 matches |
| `i` | 68 ms, 21,370 | 97 ms | 46 ms, 5,151 |
| `pr` | 91 ms, 125,751 | 68 ms | 26 ms, 81 |
| `ai` | 46 ms, 14,632 | 34 ms | 13 ms, 121 |
| `qa` | 74 ms, 6,070 | 50 ms | 3 ms, 1 |
| two-character CJK word | 16 ms, 0 | 7 ms | 8 ms, 1 |
| `the` (already allowed) | 94 ms, 88,229 | 125 ms | 103 ms, 6,859 |

A one-letter word costs no more than a common three-letter word that was already allowed, and response sizes stay in the same range (a page is at most ten highlighted passages per document). So one character is allowed, not only two.

## Fix

Nothing in the query builders changes. They already bound a short term when it appears inside a longer query, and a short whole query takes the same paths:

- document, chat, call and email content match a term under three characters as a whole word, with no prefix expansion, so `pr` finds "PR" and not "project";
- names, channel messages, projects and calendar titles match it as a prefix capped at 256 expansions, as they do for any term;
- chat and channel names are matched in Postgres with `ILIKE '%term%'` over the viewer's own rows; no trigram index is involved, so term length does not change the plan.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/channels-view.test.tsx`
- `apps/web/src/features/channels-view/queries/channel-search-source.test.ts`
- `apps/web/src/features/crm/browser-test/archive/picker-preview.tsx`
- `apps/web/src/features/email-view/queries/use-email-query.test.ts`
- `apps/web/src/features/next-soup/soup-view/create-search-state.test.ts`
- `apps/web/src/features/soup/search/create-search-state.test.ts`
- `apps/web/src/features/universal-input/actions.test.ts`
- `apps/web/src/features/universal-input/browser-test/fixture.tsx`
- `apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts`
- `apps/web/src/features/universal-input/queries/extracted-search.test.ts`
- `apps/web/src/lib/core/internal/browser-test/property-user-adapters.tsx`
- `apps/web/src/lib/queries/soup/search.test.tsx`

## Prior art

_not recorded_
