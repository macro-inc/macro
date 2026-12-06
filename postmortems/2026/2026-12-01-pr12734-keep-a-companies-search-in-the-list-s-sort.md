---
pr: 12734
title: "fix(crm): keep a Companies search in the list's sort"
date: 2026-12-01
area: "crm"
crates:
  - "crm"
  - "docs"
  - "graphql_soup_filter_input"
  - "item_filter_index"
  - "item_filters"
  - "soup"
  - "web"
paths:
  - ".sqlx/query-0005289d6f292e9f58b5b8399615affc523cdc49d41a83930470f20601a240d9.json"
  - ".sqlx/query-188e841d42c69f40e7e5bd4cdded3f764519ade124a3e1e412cf07103c43a4d1.json"
  - ".sqlx/query-29fa5e3ee3c0a224b4565c3ce14ede6916dcbcab0ddf893094cf9c2a0113b75c.json"
  - ".sqlx/query-ac96dd1a27fed73aba095954852ff7a6c4e174113f639d083e0330bbe1918345.json"
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/primitives/company-search.test.ts"
  - "apps/web/src/features/crm/primitives/company-search.ts"
  - "apps/web/src/features/crm/workspace-adapter.tsx"
  - "apps/web/src/features/next-soup/filters/filter-store/compile.test.ts"
  - "apps/web/src/features/next-soup/filters/filter-store/compile.ts"
  - "apps/web/src/features/next-soup/filters/filter-store/types.ts"
  - "apps/web/src/lib/queries/soup/graphql/ast.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/ast.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/domain/companies_repo.rs"
  - "crates/crm/src/domain/crm_transfer/records.rs"
  - "crates/crm/src/domain/service.rs"
  - "crates/crm/src/domain/service/test.rs"
  - "crates/crm/src/inbound/axum_extractors/test.rs"
  - "crates/crm/src/inbound/toolset/list_companies.rs"
  - "crates/crm/src/outbound/companies_repo.rs"
  - "crates/crm/src/outbound/companies_repo/company_listing.rs"
  - "crates/crm/src/outbound/companies_repo/list_companies_by_name.sql"
  - "crates/crm/src/outbound/companies_repo/list_companies_for_soup.sql"
  - "crates/crm/src/outbound/companies_repo/test/create_company.rs"
  - "crates/crm/src/outbound/companies_repo/test/list_companies_for_soup.rs"
  - "crates/crm/src/outbound/companies_repo/test/list_companies_for_soup_plan.rs"
  - "crates/crm/src/outbound/companies_repo/test/member_access.rs"
  - "crates/graphql_soup_filter_input/src/lib.rs"
  - "crates/item_filter_index/AGENTS.md"
  - "crates/item_filter_index/src/crm.rs"
  - "crates/item_filter_index/src/test/crm.rs"
  - "crates/item_filters/src/ast/crm_company.rs"
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/domain/models.rs"
  - "crates/soup/src/domain/models/test/exclusions.rs"
  - "crates/soup/src/domain/service.rs"
  - "crates/soup/src/domain/service/crm_association.rs"
  - "crates/soup/src/domain/service/crm_association/test.rs"
  - "crates/soup/src/domain/service/tests/crm_association.rs"
  - "docs/agent-guide/crm.md"
  - "static_assets/schema.graphql"
severity: user-facing
source: enriched
---

# fix(crm): keep a Companies search in the list's sort

[#12734](https://github.com/macro-inc/macro/pull/12734), merged 2026-12-01.

## Symptom

Searching in Companies sorted matches newest first even when the list was sorted by name.

## Root cause

The company search box set Soup's full-text search term. Search results used search-service order instead of the list's selected sort.

## Fix

`primitives/company-search.ts` sets the debounced `crmCompanySearch` filter. The CRM repository uses it to page through company matches in the requested list order.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/primitives/company-search.test.ts` and `crates/crm/src/outbound/companies_repo/test/list_companies_for_soup.rs` cover query wiring and filtered listing.

## Prior art

None found.
