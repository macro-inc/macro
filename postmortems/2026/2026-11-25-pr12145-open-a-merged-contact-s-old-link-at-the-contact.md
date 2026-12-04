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
source: backfilled
---

# fix(crm): open a merged contact's old link at the contact that stays

[#12145](https://github.com/macro-inc/macro/pull/12145), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

A merged contact's id keeps opening the contact it went into: its read answers with that contact. The web app kept the old id, though, as it did for companies before #12126. On the old id's page the Pipelines card and the properties came up empty, saving a property was refused (the GraphQL property write checks access on the exact id it is given), and a split already showing the contact that stays was opened a second time, by a click or a shift-click.

## Fix

- **Old contact links open the contact that stays, under its own id**, as old company links do. When the contact read answers with another id, the page moves to that id: in place when no other split shows it, with the old entry replaced, so Back doesn't land on it. When another split already shows it, this split steps back (or closes, if it was opened just for this) and that split comes up. Both the desktop Customers record and the touch contact page do this.
- **The read is cached under the contact that stays**, so the page that follows shows at once; a fresher entry already there is kept.
- **The merged contact's cached GraphQL record is dropped** when its read or a preview reports the merge, as a merged company's is, so cached lists stop showing it.
- **The merged-record cache drop now takes effect, for companies too.** It runs inside the record read, which on a page load comes before the cache owner has answered, and it sent the generation it held then. The owner refused the removal as stale ("Cache permission changed; fetch the content again" in the console), so the merged record stayed cached. It now asks the owner for its current generation (outside the session's write, so a sign-out never waits on it) and leaves the stamp to the cache host, which fences a removal with the generation it has observed, as other record removals do. Each cache drops a merged record once: a merged id never comes back, and every drop refetches the in-flight queries it fences.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-company/component/CompanyBlockAdapter.test.tsx`
- `apps/web/src/features/block-contact/component/ContactBlockAdapter.test.tsx`
- `apps/web/src/features/crm/queries/merged-company.test.tsx`
- `apps/web/src/features/crm/queries/merged-record.test.tsx`
- `apps/web/src/features/crm/queries/previews.test.ts`
- `apps/web/src/features/crm/route-adapter.test.tsx`
- `apps/web/src/features/crm/views/record-detail.test.tsx`
- `apps/web/src/lib/service-clients/service-storage/crm-record-merge.test.ts`

## Prior art

_not recorded_
