---
pr: 277
title: "fix(crm): keep archived companies across paged and name-sorted exact-id lists"
date: 2026-12-09
area: "crm"
crates:
  - "complete_graph"
  - "crm_core"
  - "crm_outbound"
  - "graphql_soup"
  - "soup_core"
  - "backend_integration_tests"
paths:
  - "crates/databases/crm/core/src/companies_repo.rs"
  - "crates/databases/crm/outbound/src/companies_repo.rs"
  - "crates/databases/crm/outbound/src/companies_repo/list_companies_by_name.sql"
  - "crates/databases/crm/outbound/src/companies_repo/test/list_companies_for_soup.rs"
  - "crates/graphql/complete_graph/Cargo.toml"
  - "crates/graphql/complete_graph/src/schema/test/crm_record.rs"
  - "crates/graphql/complete_graph/src/schema/test/crm_record/archived_company.rs"
  - "crates/graphql/complete_graph/src/schema/test/crm_record/archived_company/fakes.rs"
  - "crates/graphql/graphql_soup/AGENTS.md"
  - "crates/search/soup/soup/core/src/models.rs"
  - "crates/search/soup/soup/core/src/models/test/exclusions.rs"
  - "crates/search/soup/soup/core/src/service/tests/crm_association.rs"
  - "crates/testing/backend_integration_tests/tests/crm/http/member_access.rs"
severity: user-facing
source: written
---

# fix(crm): keep archived companies across paged and name-sorted exact-id lists

[#277](https://github.com/macro-inc/macro-internal/pull/277).

## Symptom

When a team admin or owner listed an explicit set of CRM companies (up to 500 IDs), archived companies appeared on the first timestamp-sorted page, but were silently dropped on cursor continuation pages (`Query::Cursor`) and whenever the list was sorted by `Name` (`SoupQuery::Property`). Direct SQL callers passing `> 500` explicit IDs on `Name` sort with `hidden = NULL` also lacked the `<= 500` SQL bound enforced on timestamp sorts.

## Root cause

In `#14905`, `SoupRequest::build_crm_company_request` gated `CrmCompanyHiddenFilter::IncludeHidden` on `matches!(&self.cursor, SoupQuery::Simple(SimpleQueryInner(Query::Sort(_, _))))`, excluding both `Query::Cursor` continuations and `SoupQuery::Property` (`Name`) sorts even though `crm_list_order()` handles all four and `contact_ids_only` already applied across all of them. Separately, `list_companies_by_name.sql` accepted `$5::bool IS NULL` for any `cardinality($2::uuid[]) > 0` without enforcing the `<= 500` cap in SQL.

## Fix

Removed the initial-`Query::Sort`-only gate in `SoupRequest::build_crm_company_request` so bounded (`1..=500`) pure-ID company lookups emit `CrmCompanyHiddenFilter::IncludeHidden` uniformly across initial pages and `Query::Cursor` continuations for both timestamp and `Name` sorts, matching `contact_ids_only` while keeping favorites, CRM associations, property filters, search, and open browse active-only. Updated `list_companies_by_name.sql` to enforce `((cardinality($2::uuid[]) <= 500 AND $5::bool IS NULL) OR c.hidden = COALESCE($5::bool, FALSE))` inside its single `OFFSET 0`-fenced explicit-ID arm so `> 500` explicit IDs default to active-only without losing the PK-probe plan under stale statistics. Plain members continue to be narrowed to `VisibleOnly` in `CrmServiceImpl::list_companies_for_soup`.

## How it was found

Found in post-merge review of `#14905` and reproduced with a local test (MACRO-8763).

## Prevention

Expanded unit and integration coverage across `soup_core` (`exclusions.rs`, `crm_association.rs`), `crm_outbound` (`list_companies_for_soup.rs`), and `backend_integration_tests` (`crm_http` `member_access.rs`) to test cursor continuations, `Name` sorts, and the `> 500` SQL cap. Added end-to-end GraphQL `soupEntity` and `soup` tests in `complete_graph` (`archived_company.rs`) wired through `SoupImpl`, `CrmServiceImpl`, `PrimarySoupItemLoader`, `OptionalMacroUserTeamExtractorV2`, and `RoleTeamAccessService` verifying admin/owner vs. plain member visibility across single-company reads, cursor continuations, and `Name` sorts.

## Prior art

- [#14905](https://github.com/macro-inc/macro/pull/14905) `postmortems/2026/2026-12-08-pr14905-resolve-archived-companies-for-admins-on-exact-id-soup-reads.md`: introduced `CrmCompanyHiddenFilter::IncludeHidden` for exact-ID company lookups, but gated it only on initial `SoupQuery::Simple(Query::Sort)`, omitted the `<= 500` SQL bound in `list_companies_by_name.sql`, and left GraphQL `soupEntity`/`soup` admin-vs-member coverage absent.
- [#3651](https://github.com/macro-inc/macro/pull/3651) `postmortems/2026/2026-05-29-pr3651-paginate-crm-companies-past-the-cursor.md`: CRM company request rules must hold uniformly across initial sorts and cursor continuations via `crm_list_order()`.
- [#11428](https://github.com/macro-inc/macro/pull/11428) `postmortems/2026/2026-11-19-pr11428-bound-email-rule-target-and-company-label-lookups.md`: bounded explicit-ID lookups use `OFFSET 0` PK fences so stale planner estimates cannot fall back to full-team scans.
- [#12734](https://github.com/macro-inc/macro/pull/12734) `postmortems/2026/2026-12-01-pr12734-keep-a-companies-search-in-the-list-s-sort.md`: `$10` search predicates must remain on every candidate branch of `list_companies_by_name.sql` while searched queries stay `VisibleOnly`.
- [#9211](https://github.com/macro-inc/macro/pull/9211) `postmortems/2026/2026-11-02-pr9211-read-agent-session-rows-with-the-viewer-s-team.md`: GraphQL `soupEntity` and `soup` tests must resolve viewer team receipts through `EntityAccessService`.

Pattern: CRM company Soup invariants repeatedly drift across query modes (`Query::Sort` vs `Query::Cursor` vs `SoupQuery::Property`) and across parallel timestamp/name SQL queries (`list_companies_for_soup.sql` vs `list_companies_by_name.sql`).
