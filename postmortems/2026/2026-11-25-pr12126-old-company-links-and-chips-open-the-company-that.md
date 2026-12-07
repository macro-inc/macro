---
pr: 12126
title: "fix(crm): old company links and chips open the company that stays"
date: 2026-11-25
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.test.tsx"
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.tsx"
  - "apps/web/src/features/crm/context/workspace-context.tsx"
  - "apps/web/src/features/crm/crm-merged-company.ts"
  - "apps/web/src/features/crm/preview-adapter.ts"
  - "apps/web/src/features/crm/queries/companies.ts"
  - "apps/web/src/features/crm/queries/merged-company.test.tsx"
  - "apps/web/src/features/crm/queries/previews.test.ts"
  - "apps/web/src/features/crm/queries/previews.ts"
  - "apps/web/src/features/crm/route-adapter.test.tsx"
  - "apps/web/src/features/crm/route-adapter.ts"
  - "apps/web/src/features/crm/views/company-detail.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/record-detail.test.tsx"
  - "apps/web/src/features/crm/views/record-detail.tsx"
  - "apps/web/src/lib/queries/preview/graphql.ts"
  - "apps/web/src/lib/queries/preview/tests/merged-company-preview.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-company-merge.ts"
severity: user-facing
source: enriched
---

# fix(crm): old company links and chips open the company that stays

[#12126](https://github.com/macro-inc/macro/pull/12126), merged 2026-11-25.

## Symptom

Old links to a merged company could open empty sections, duplicate an existing split, or show the old company name in chips.

## Root cause

Company reads returned the survivor, but navigation and cached previews kept using the retired ID.

## Fix

`crm-merged-company.ts` replaces the current entry with the survivor or activates its existing split. `CompanyBlockAdapter.tsx` and the CRM route use that behavior, and `preview-adapter.ts` retires stale company previews.

## How it was found

_not recorded_

## Prevention

`CompanyBlockAdapter.test.tsx`, the CRM route and merged-company tests, and `preview/tests/merged-company-preview.test.ts` cover navigation and cached chip names.

## Prior art

None found.
