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
source: enriched
---

# fix(soup): paginate crm_companies past the cursor

[#3651](https://github.com/macro-inc/macro/pull/3651), merged 2026-05-29.

## Symptom

The entity feed returned the first page of CRM companies again on later pages, preventing the cursor from advancing.

## Root cause

`build_crm_company_request` did not forward the previous page's position, and `list_companies_for_soup` had no keyset predicate. The merge trusted the source queries to apply the cursor.

## Fix

The soup request passes a `CrmCompanySoupCursor` with the previous row's sort timestamp and ID to the CRM service. The repository applies the two-part cursor in `limited_companies` so subsequent pages return later rows.

## How it was found

_not recorded_

## Prevention

`list_for_soup_paginates_past_cursor` in `crm/src/outbound/companies_repo/test.rs` walks five companies with a page size of two and checks the follow-up pages.

## Prior art

- [#64](https://github.com/macro-inc/macro/pull/64): Fixed cursor handling for the same feed.
