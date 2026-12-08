---
pr: 14905
title: "fix(crm): resolve archived companies for admins on exact-id Soup reads"
date: 2026-12-08
area: "crm"
crates:
  - "crm_core"
  - "crm_inbound"
  - "crm_outbound"
  - "graphql_soup"
  - "item_filter_index"
  - "soup_core"
  - "backend_integration_tests"
paths:
  - "crates/databases/crm/core/src/companies_repo.rs"
  - "crates/databases/crm/core/src/crm_transfer/records.rs"
  - "crates/databases/crm/core/src/service.rs"
  - "crates/databases/crm/core/src/service/test.rs"
  - "crates/databases/crm/inbound/src/axum_extractors/test.rs"
  - "crates/databases/crm/inbound/src/toolset/list_companies.rs"
  - "crates/databases/crm/outbound/src/companies_repo.rs"
  - "crates/databases/crm/outbound/src/companies_repo/company_listing.rs"
  - "crates/databases/crm/outbound/src/companies_repo/list_companies_by_name.sql"
  - "crates/databases/crm/outbound/src/companies_repo/list_companies_for_soup.sql"
  - "crates/databases/crm/outbound/src/companies_repo/test/create_company.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/list_companies_for_soup.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/list_companies_for_soup_plan.rs"
  - "crates/graphql/graphql_soup/AGENTS.md"
  - "crates/local_cache/item_filter_index/AGENTS.md"
  - "crates/local_cache/item_filter_index/src/crm.rs"
  - "crates/local_cache/item_filter_index/src/test/crm.rs"
  - "crates/search/soup/soup/core/src/models.rs"
  - "crates/search/soup/soup/core/src/models/test/exclusions.rs"
  - "crates/search/soup/soup/core/src/service.rs"
  - "crates/search/soup/soup/core/src/service/crm_association/test.rs"
  - "crates/search/soup/soup/core/src/service/tests/crm_association.rs"
  - "crates/testing/backend_integration_tests/tests/crm/http/member_access.rs"
severity: user-facing
source: written
---

# fix(crm): resolve archived companies for admins on exact-id Soup reads

[#14905](https://github.com/macro-inc/macro/pull/14905).

## Symptom

When a team admin or owner opened an archived CRM company, the header, contacts, and discussion loaded normally, while the Properties and Pipelines panels rendered empty and Activity showed as unavailable.

## Root cause

`GET /crm/companies/:id` admits archived companies when `access.include_hidden()` holds (team admin or owner), whereas the Properties (`user.soupEntity(CRM_COMPANY, id)`), Activity (`EntityActivity`), and Pipelines (`CrmRecordPipelineEntries`) panels resolve the company through Soup with a pure `crmCompanyFilter: { literal: { id } }` and no `hidden` literal. `SoupRequest::build_crm_company_request` passed `hidden: None`, and `list_companies_for_soup.sql` filtered `c.hidden = COALESCE($5::bool, FALSE)`, hiding every archived company from every caller.

## Fix

Replaced `Option<bool>` with `CrmCompanyHiddenFilter::{VisibleOnly, HiddenOnly, IncludeHidden}` and `MAX_EXACT_ID_INCLUDE_HIDDEN = 500`. `SoupRequest::build_crm_company_request` emits `IncludeHidden` only for initial `Simple(Query::Sort)` pure-ID company lookups (`1..=500` IDs without `hidden`, favorites, associations, or property filters), and `SoupService` clamps it back to `VisibleOnly` on favorites and CRM associations. `CrmServiceImpl::list_companies_for_soup` admits `IncludeHidden` only when `access.include_hidden()` holds for `1..=500` IDs and narrows plain members, browse lists, and oversized batches to `VisibleOnly`. The `OFFSET 0`-fenced `BETWEEN 1 AND 500` PK branch of `list_companies_for_soup.sql` and explicit-ID branch of `list_companies_by_name.sql` accept `$5 IS NULL`, while the `> 500` and browse branches stay `COALESCE($5::bool, FALSE)`. `item_filter_index` routes bare company ID filters to the network.

## How it was found

Observed while verifying company Properties rendering on an archived company in a staging environment (MACRO-8709), then traced across all company page panels to the shared Soup exact-ID read.

## Prevention

Added unit tests in `crm_core` (`soup_company_hidden_policy_matches_single_company_role_rules`), `soup_core` (`exact_company_id_lookups_include_hidden_while_lists_and_search_stay_visible_only`, `favorites_and_crm_association_clamp_company_id_lookups_to_visible_only`), and `item_filter_index`, Postgres repository and plan tests in `crm_outbound` (`list_companies_for_soup.rs`, `list_companies_for_soup_plan.rs`), and an end-to-end role test in `backend_integration_tests` (`archived_company_soup_lookup_matches_single_company_role_rules`).

## Prior art

- [#8091](https://github.com/macro-inc/macro/pull/8091) `postmortems/2026/2026-10-19-pr8091-read-an-entity-s-properties-from-the-primary.md`: switched `EntityProperties` to read via `user.soupEntity` (`PrimarySoupItemLoader`) for primary-read consistency, routing company Properties through exact-ID Soup lookups.
- [#13795](https://github.com/macro-inc/macro/pull/13795) `postmortems/2026/2026-12-04-pr13795-list-teammates-crm-changes-the-viewer-can-open-in-team.md`: established that team admins and owners alone see archived CRM records (`access.include_hidden()`) while plain members see only active records.
- [#13649](https://github.com/macro-inc/macro/pull/13649) `postmortems/2026/2026-12-04-pr13649-say-why-a-records-emails-are-hidden-instead-of-failing-to-load.md`: confirmed archived CRM email panels intentionally stay hidden with a notice rather than querying mail.
