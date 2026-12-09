---
pr: 12145
title: "fix(crm): open a merged contact's old link at the contact that stays"
date: 2026-11-25
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.test.tsx"
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.test.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.tsx"
  - "apps/web/src/features/crm/context/workspace-context.tsx"
  - "apps/web/src/features/crm/core/record.ts"
  - "apps/web/src/features/crm/crm-merged-record.ts"
  - "apps/web/src/features/crm/preview-adapter.ts"
  - "apps/web/src/features/crm/queries/companies.ts"
  - "apps/web/src/features/crm/queries/contacts.ts"
  - "apps/web/src/features/crm/queries/merged-company.test.tsx"
  - "apps/web/src/features/crm/queries/merged-record.test.tsx"
  - "apps/web/src/features/crm/queries/previews.test.ts"
  - "apps/web/src/features/crm/queries/previews.ts"
  - "apps/web/src/features/crm/route-adapter.test.tsx"
  - "apps/web/src/features/crm/route-adapter.ts"
  - "apps/web/src/features/crm/views/contact-detail.tsx"
  - "apps/web/src/features/crm/views/record-detail.test.tsx"
  - "apps/web/src/features/crm/views/record-detail.tsx"
  - "apps/web/src/lib/service-clients/service-storage/crm-company-merge.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-record-merge.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-record-merge.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): open a merged contact's old link at the contact that stays

[#12145](https://github.com/macro-inc/macro/pull/12145), merged 2026-11-25.

## Symptom

An old merged-contact link could open a page with empty properties and pipelines, reject
saves, or duplicate a split already showing the surviving contact.

## Root cause

The contact query returned the surviving record, but the route and property actions
still used the old ID. Merged-record cache eviction could also race cache owner
initialization.

## Fix

`apps/web/src/features/crm/crm-merged-record.ts` shares survivor navigation between
contacts and companies. `queries/contacts.ts` caches the survivor under its own ID, and
read and preview paths evict merged records with the active cache generation. The
adapters reuse an existing survivor split when possible.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/queries/merged-record.test.tsx` and `merged-company.test.tsx`
cover merged data and cache handling. Contact and company adapter tests and
`crm/route-adapter.test.tsx` cover survivor navigation.

## Prior art

- [#12126](https://github.com/macro-inc/macro/pull/12126): Adds survivor navigation for old company links.
