---
pr: 11065
title: "fix(search): apply Sent, Drafts and attachment filters in email search"
date: 2026-11-17
area: "search"
crates:
  - "email_db_client"
  - "item_filters"
  - "sdk"
  - "search_service"
  - "web"
paths:
  - ".sqlx/query-5177ff3be7424ca0bebe20755edb0ef679e07c5b780ac401511f394dcb2ae035.json"
  - ".sqlx/query-a32495309092d559a4a547ee96a04752a276e2e2ef026b74c81708f0f6ad5091.json"
  - ".sqlx/query-c7ba3cc8ea3fb82aa7f7d3a2a4c9c9fbf5a41edb8dfbc42a54a33eaf04fc4ff7.json"
  - ".sqlx/query-d53ffaf66a4eeaf0ba20a0f651cdfe6024107e82d4a78f563eeb5ebb0ee5e3b9.json"
  - "apps/web/src/features/email-view/queries/email-query.test.ts"
  - "apps/web/src/features/email-view/queries/email-search.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/attachmentKind.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailFilters.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailFiltersView.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailSearchView.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/index.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/attachmentKind.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailFilters.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailFiltersView.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailSearchView.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/email_db_client/AGENTS.md"
  - "crates/email_db_client/src/threads/search_filters.rs"
  - "crates/email_db_client/src/threads/search_filters/test.rs"
  - "crates/email_db_client/src/threads/update.rs"
  - "crates/item_filters/src/ast.rs"
  - "crates/item_filters/src/ast/email.rs"
  - "crates/item_filters/src/ast/tests.rs"
  - "crates/item_filters/src/lib.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/search_service/src/domain/email_search.rs"
  - "crates/search_service/src/domain/email_search/test.rs"
  - "crates/search_service/src/outbound/email_search.rs"
  - "docs/agent-guide/email.md"
  - "packages/sdk/generated/search/index.ts"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/search.json"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: enriched
---

# fix(search): apply Sent, Drafts and attachment filters in email search

[#11065](https://github.com/macro-inc/macro/pull/11065), merged 2026-11-17.

## Symptom

Searching Sent or Drafts could match all mail. An attachment filter could show no results when relevant matches were on later pages.

## Root cause

Sent and Drafts did not send a search scope, and attachment filtering only pruned individual result pages on the client.

## Fix

Send Sent, Drafts, and attachment filters from `email-search.ts` and apply them in search before pagination. Match the Email view's definitions so valid results can fill the page.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-view/queries/email-query.test.ts` and `use-email-query.test.ts` cover scoped searches and attachment filters.

## Prior art

- [#11050](https://github.com/macro-inc/macro/pull/11050): It moved other email filters into search before pagination.
