---
pr: 4355
title: "fix(search): force exact matching for quoted search terms"
date: 2026-06-26
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
  - "js/app/packages/service-clients/service-cognition/generated/tools/schemas.ts"
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "rust/cloud-storage/ai_tools/src/search/search_service/content.rs"
  - "rust/cloud-storage/ai_tools/src/search/search_service/name.rs"
  - "rust/cloud-storage/ai_tools/src/search/search_service/types.rs"
  - "rust/cloud-storage/opensearch_client/src/search/emails.rs"
  - "rust/cloud-storage/opensearch_client/src/search/emails/test.rs"
  - "rust/cloud-storage/opensearch_client/src/search/unified/test.rs"
severity: user-facing
source: enriched
---

# fix(search): force exact matching for quoted search terms

[#4355](https://github.com/macro-inc/macro/pull/4355), merged 2026-06-26.

## Symptom

A fully quoted search term could still match words with the same prefix.

## Root cause

`createSearchState` did not send exact mode for a single quoted term. The email query path also hard-coded a prefix wildcard regardless of `match_type`.

## Fix

`create-search-state.ts` requests exact mode for a fully quoted term. The OpenSearch email query honors exact mode, and `ContentSearch` and `NameSearch` expose an optional `matchType`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2778](https://github.com/macro-inc/macro/pull/2778): Added prefix matching to email text search.
- [#3473](https://github.com/macro-inc/macro/pull/3473): Addressed another quoted-query case in email search.
