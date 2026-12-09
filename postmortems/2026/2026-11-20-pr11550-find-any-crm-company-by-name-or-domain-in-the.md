---
pr: 11550
title: "fix(property): find any CRM company by name or domain in the Companies picker"
date: 2026-11-20
area: "property"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/crm-search.ts"
  - "apps/web/src/features/crm/queries/company-search.test.ts"
  - "apps/web/src/features/crm/queries/company-search.ts"
  - "apps/web/src/features/property/editors/popover/EntityEditor.test.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.test.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
  - "apps/web/src/features/property/editors/selectors/entityUtils.ts"
severity: user-facing
source: enriched
---

# fix(property): find any CRM company by name or domain in the Companies picker

[#11550](https://github.com/macro-inc/macro/pull/11550), merged 2026-11-20.

## Symptom

The task Companies picker could report no results for a company visible in Customers, including matches typed by domain.

## Root cause

The picker searched Quick Access data only and ranked matches by company name even when the source had matched a domain.

## Fix

Add `useCrmCompanySearchSource` in `crm-search.ts` to query company names and domains beyond the local set. Merge those results in `PropertyEntitySelector.tsx` and keep domain matches in ranking.

## How it was found

The PR body records reproducing the missing match against a large dev company list.

## Prevention

`company-search.test.ts` covers the new company search source.

## Prior art

None found.
