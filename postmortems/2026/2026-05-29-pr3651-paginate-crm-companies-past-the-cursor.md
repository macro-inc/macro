---
pr: 3651
title: "fix(soup): paginate crm_companies past the cursor"
date: 2026-05-29
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-fc567a15d9fdb4dd36547a34b9b3d43ef5cb4e898a074e2655d84efcad25dc4d.json"
  - "rust/cloud-storage/crm/src/domain/companies_repo.rs"
  - "rust/cloud-storage/crm/src/domain/service.rs"
  - "rust/cloud-storage/crm/src/outbound/companies_repo.rs"
  - "rust/cloud-storage/crm/src/outbound/companies_repo/test.rs"
  - "rust/cloud-storage/soup/src/domain/models.rs"
  - "rust/cloud-storage/soup/src/domain/service.rs"
severity: user-facing
source: backfilled
---

# fix(soup): paginate crm_companies past the cursor

[#3651](https://github.com/macro-inc/macro/pull/3651), merged 2026-05-29.

## Symptom

The soup feed fans out into independent sub-queries (main soup, email, comms, calls, **crm_companies**, foreign entities) that are merged, sorted `DESC`, and truncated to the page limit. Each sub-query is responsible for seeking past the incoming cursor — the merge layer (`into_page`) does not re-filter by cursor.

The `crm_companies` sub-query never applied the cursor:

- `build_crm_company_request` extracted only the sort method and id filter from the cursor,
- `GetCrmCompaniesRequest` carried no cursor, and
- `list_companies_for_soup`'s SQL had no keyset predicate,

so it always returned offset 0. The same top-N companies (highest `last_interaction` / `first_interaction`) then floated to the top of every page after the merge sort, so the cursor never advanced — **every page re-served the first page of companies.**

## Root cause

_not recorded_

## Fix

Thread the keyset cursor through all three layers, mirroring the main soup query's `(sort_ts, id::text) < (cursor_ts, cursor_id)` seek in `pg_soup_repo/expanded/by_cursor.rs`:

- **`crm` port** — new `CrmCompanySoupCursor { last_sort_ts, last_id }`; added a `cursor` param to `CompaniesRepository::list_companies_for_soup` and the `CrmService` trait / impls (including `NoOpCrmService`).
- **`crm` SQL** — added the keyset predicate to the `limited_companies` CTE so it returns only rows that sort strictly after the cursor (`NULL` cursor = first page). Regenerated the `.sqlx` cache.
- **`soup`** — `build_crm_company_request` now captures `last_val` + `id` from the cursor branch and passes them through `GetCrmCompaniesRequest`; `handle_crm_company_request` forwards the cursor to the CRM service.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
