---
pr: 11050
title: "fix(search): apply every email filter in search before pagination"
date: 2026-11-17
area: "search"
crates:
  - "email_db_client"
  - "entity_access"
  - "item_filters"
  - "opensearch_client"
  - "sdk"
  - "search_service"
  - "web"
paths:
  - ".sqlx/query-6de7539312a87a0002371ed729752533dede90da9f378146d317ec4578d2e839.json"
  - ".sqlx/query-a32495309092d559a4a547ee96a04752a276e2e2ef026b74c81708f0f6ad5091.json"
  - ".sqlx/query-f75c096e5dd2f79595576d03b05949d83ef49de7e0d695d4b6c0f52c98e067dd.json"
  - "apps/web/src/features/email-view/queries/email-query.test.ts"
  - "apps/web/src/features/email-view/queries/email-search.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailFilters.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailFiltersDone.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/index.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailFilters.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailFiltersDone.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/email_db_client/src/threads/mod.rs"
  - "crates/email_db_client/src/threads/search_filters.rs"
  - "crates/email_db_client/src/threads/search_filters/test.rs"
  - "crates/entity_access/src/outbound.rs"
  - "crates/entity_access/src/outbound/pg_access_repo.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/email_thread_shares.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/email_thread_shares/test.rs"
  - "crates/item_filters/src/ast/email.rs"
  - "crates/item_filters/src/ast/tests.rs"
  - "crates/item_filters/src/lib.rs"
  - "crates/opensearch_client/src/search/emails.rs"
  - "crates/opensearch_client/src/search/emails/test.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/context.rs"
  - "crates/search_service/src/api/search/email.rs"
  - "crates/search_service/src/api/search/simple/filter.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/search_service/src/domain.rs"
  - "crates/search_service/src/domain/email_search.rs"
  - "crates/search_service/src/domain/email_search/test.rs"
  - "crates/search_service/src/outbound.rs"
  - "crates/search_service/src/outbound/email_search.rs"
  - "docs/agent-guide/email.md"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/search.json"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: enriched
---

# fix(search): apply every email filter in search before pagination

[#11050](https://github.com/macro-inc/macro/pull/11050), merged 2026-11-17.

## Symptom

Email search ignored some active Mail filters, producing irrelevant matches and short or empty pages after client filtering.

## Root cause

The search service forwarded only some email filters to OpenSearch and dropped scope and state predicates such as shared, thread IDs, calendar-only, and unread.

## Fix

`domain/email_search.rs` resolves the eligible threads before indexing the search request, and OpenSearch applies the required thread IDs before pagination. The web sends the thread-level Done filter for Archive and Done views.

## How it was found

Dev queries comparing requested filters with returned and displayed rows exposed the mismatch.

## Prevention

`crates/email_db_client/src/threads/search_filters/test.rs` and `crates/item_filters/src/ast/tests.rs` cover filter resolution. `apps/web/src/features/email-view/queries/email-query.test.ts` covers client filters.

## Prior art

None found.
