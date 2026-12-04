---
pr: 12159
title: "fix(crm): open a record tab link on that tab on phones"
date: 2026-11-25
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/split-router/app-middleware.ts"
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.test.tsx"
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.test.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/crm-record-block.ts"
  - "apps/web/src/features/crm/crm-route.test.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): open a record tab link on that tab on phones

[#12159](https://github.com/macro-inc/macro/pull/12159), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On phones and tablets, a Customers record URL redirects to the record's own page, and the redirect dropped the section, so a link like `/app/companies/company/<id>/team` or `/app/companies/contact/<id>/tasks` always opened on Overview. The redirect now adds the section to the page's search (`sN.crm-section.section`), keeping what else the link carried, and the company and contact pages open on it once through a shared `createRecordSection`, then take it out of the URL, so the section menu, Back and later section changes keep using the history entry as before; a section the record type lacks (Team on a contact) opens Overview.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-company/component/CompanyBlockAdapter.test.tsx`
- `apps/web/src/features/block-contact/component/ContactBlockAdapter.test.tsx`
- `apps/web/src/features/crm/crm-route.test.ts`

## Prior art

_not recorded_
