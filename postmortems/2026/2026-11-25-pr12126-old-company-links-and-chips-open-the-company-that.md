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
source: backfilled
---

# fix(crm): old company links and chips open the company that stays

[#12126](https://github.com/macro-inc/macro/pull/12126), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

A merged company's id keeps opening the company it went into: its read answers with that company. The web app kept the old id, though. Sections that read by id (Pipelines, record details) came up empty, a split already showing the company that stays was opened a second time, and mention chips in a browser that had shown the old company went back to its old name.

## Fix

- **Old links and chips open the company that stays, under its own id.** When a company read answers with another id, the page moves to that id: in place when no other split shows it, with the old entry replaced, so Back doesn't land on it. When another split already shows it, this split steps back (or closes, if it was opened just for this) and that split comes up, as any open of an entity shown elsewhere does. Desktop Customers records and the touch company page both do this. Shift-click still opens a new split when the company isn't shown anywhere.
- **The read is cached under the company that stays.** The answer seeds that company's own cache entry, so the page that follows shows at once. A fresher entry is kept.
- **Chips name the company that stays.** The server stops answering for a merged company's id, but the local GraphQL cache kept its last title, and a cached title was never checked against the server. For a company chip, once the server has answered without the record, the cached title no longer stands in: the chip reads the REST preview, which names the company that stays. A preview or read that reports a merge also drops the stale cached record, so a reload doesn't show the old name.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-company/component/CompanyBlockAdapter.test.tsx`
- `apps/web/src/features/crm/queries/merged-company.test.tsx`
- `apps/web/src/features/crm/queries/previews.test.ts`
- `apps/web/src/features/crm/route-adapter.test.tsx`
- `apps/web/src/features/crm/views/record-detail.test.tsx`
- `apps/web/src/lib/queries/preview/tests/merged-company-preview.test.ts`

## Prior art

_not recorded_
