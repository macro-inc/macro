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
source: backfilled
---

# fix(crm): keep a Companies search in the list's sort

[#12734](https://github.com/macro-inc/macro/pull/12734), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

With Companies sorted by name, typing in **Search companies** listed the matches newest first. People search already kept its order.

People search is a Soup filter (`crmContactSearch`) that the CRM contact listing applies on the server, paging in the chosen sort. Companies search set the Soup view's search text instead, which queries the full-text search service. The Soup view shows search results in the service's order and never applies the list's sort during a search (`soup-view-context` sorts only when `!search.isSearching()`).

## Fix

Companies now search the way People and Sales Tasks do: the search reruns the list's own query.

```
Search companies box (primitives/company-search.ts, 250 ms pause)
  -> crmCompanySearch query filter
  -> AST ccf { search }  /  GraphQL GraphqlCrmCompanyLiteral { search }
  -> Soup CRM company leg (extractor takes one text)
  -> list_companies_for_soup(.., search, sort, ..)
       timestamp sorts: list_companies_for_soup.sql   $9 in every branch
       name sorts:      list_companies_by_name.sql    $10 in both candidate branches
```

- A company matches when its name (its own, else a domain's directory name) or any of its domains contains the text, case-insensitively. Both SQL files use the same predicate text, so matching does not depend on the sort.
- Results page in the list's sort, name or time, in both directions, with the usual cursor. Grouping by Stage applies to them as to the full list.
- The Soup extractor fails closed: two different search texts, or a search under an `Or`, skip the company leg, as conflicting `hidden` literals already do.
- A searched timestamp listing runs under the name listing's 15-second statement timeout, because a rare match reads the team before the page fills. Unsearched listings run as before.
- The local Soup index (`item_filter_index`) does not compile a company search, so a searched list always loads from the server, as contact email and text search already do.
- A backend without the new `search` field refuses the whole list query. The web app can be live before its backend (the deploy job returns before new tasks serve, and a failed rollout rolls back under the new web app), so when the list's error is that refusal the box clears the filter and searches through the search service, as before, until the workspace remounts. The PR preview, which runs this web app on dev's current backend, exercises that path.
- The workspace's `searchText` is now the company search box, so saved views keep working. The `crmCompanySearch` filter is the box's source of truth: when a URL tab change, a view or a per-tab restore replaces the filters, the box shows the new value and drops a search still waiting.
- A view or stored entry that still holds the older `searchText` restores into the restored tab's own search: `crmContactSearch` on People, `crmCompanySearch` on Companies and lists.

## How it was found

_not recorded_

## Prevention

- `companies_repo/test/list_companies_for_soup.rs`: `search_keeps_each_sort_and_its_paging` seeds matches by own name, directory name, primary and later domain, plus non-matching, hidden and other-team companies, and walks every sort at page sizes 1, 2 and 100 with a mixed-case search; explicit ids and the hidden view are searched too.
- `soup` `models/test/exclusions.rs`: a search reaches the company request with ids and hidden; two texts or a search under `Or` skip the leg.
- Web: the compile and GraphQL AST mappings of `crmCompanySearch` (both fail on main), and `company-search.test.ts` for the box's pause, clear and restore.
- The 6876 plan test passes the new parameter as NULL.

## Prior art

_not recorded_
