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
source: backfilled
---

# fix(search): force exact matching for quoted search terms

[#4355](https://github.com/macro-inc/macro/pull/4355), merged 2026-06-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Quoting a single term in search didn't force exact matching. The search view now sends `match_type: exact` for a fully-quoted query, and the email text query honors `exact` — it previously hardcoded a prefix wildcard and ignored `match_type`, so an exact search still matched any word sharing the prefix (documents and channels already honored it). The `ContentSearch`/`NameSearch` AI tools also gain an optional `matchType` (partial default, or exact) so the model can request whole-token matching.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
