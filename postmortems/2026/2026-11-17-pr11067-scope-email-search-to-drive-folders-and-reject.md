---
pr: 11067
title: "fix(search): scope email search to Drive folders and reject CRM filters"
date: 2026-11-17
area: "search"
crates:
  - "entity_access"
  - "item_filters"
  - "sdk"
  - "search_service"
  - "web"
paths:
  - ".sqlx/query-88c099e6460c3ef3661cd198197cdfd7837034ec8304182f3d31afb958fdcbd0.json"
  - ".sqlx/query-ef4f197edf8554d80a138476eff3f62f97fd8eaec98e06d375886ef531448e90.json"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailFilters.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailFilters.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/entity_access/src/outbound.rs"
  - "crates/entity_access/src/outbound/pg_access_repo.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/email_thread_shares.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/email_thread_shares/test.rs"
  - "crates/item_filters/src/lib.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/simple.rs"
  - "crates/search_service/src/api/search/simple/filter.rs"
  - "crates/search_service/src/api/search/simple/filter/test.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/domain/email_search.rs"
  - "crates/search_service/src/domain/email_search/test.rs"
  - "crates/search_service/src/outbound/email_search.rs"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/search.json"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: enriched
---

# fix(search): scope email search to Drive folders and reject CRM filters

[#11067](https://github.com/macro-inc/macro/pull/11067), merged 2026-11-17.

## Symptom

A folder-scoped email search could return unrelated threads, and the API silently ignored CRM email filters.

## Root cause

The email search service accepted `project_ids`, `crm_domains`, and `crm_addresses` without applying them.

## Fix

The search service resolves a bounded folder thread set through the same access rules as the email list. It rejects unsupported CRM email filters explicitly.

## How it was found

_not recorded_

## Prevention

`crates/search_service/src/domain/email_search/test.rs`, `src/api/search/simple/filter/test.rs`, and `crates/entity_access/src/outbound/pg_access_repo/queries/email_thread_shares/test.rs` cover filtering and access.

## Prior art

- [#11050](https://github.com/macro-inc/macro/pull/11050): Applied email filters before pagination.
- [#11065](https://github.com/macro-inc/macro/pull/11065): Added Sent, Drafts, and attachment filtering.
