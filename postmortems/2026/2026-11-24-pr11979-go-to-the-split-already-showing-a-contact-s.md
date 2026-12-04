---
pr: 11979
title: "fix(crm): go to the split already showing a contact's company"
date: 2026-11-24
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/archive/contact-edit.browser.e2e.ts"
  - "apps/web/src/features/crm/components/contact-company-property.tsx"
  - "apps/web/src/features/crm/context/workspace-context.tsx"
  - "apps/web/src/features/crm/route-adapter.test.tsx"
  - "apps/web/src/features/crm/route-adapter.ts"
  - "apps/web/src/features/crm/views/contact-properties.tsx"
  - "apps/web/src/features/crm/views/record-detail.test.tsx"
  - "apps/web/src/features/crm/views/record-detail.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): go to the split already showing a contact's company

[#11979](https://github.com/macro-inc/macro/pull/11979), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- `CrmRoute.open` takes `followLink`. Record pushes inside Customers pass `allowDuplicate: true` on purpose, so a record opened from a list opens where it was asked. The contact's company link now goes without it. The split router hands that visit to the pane holding the company's claim (`block:company:<id>`) and activates it. When no other pane shows the company, it opens in place, after the contact in the breadcrumb trail, as before.
- The name button no longer takes focus on mousedown: the contact view wraps its open handler in `useSplitNavigationHandler`, as entity link pills and mention links do. Otherwise the split focus tracker hands activation back to the contact's split a moment after the router activates the company's.
- No change to the split router or to shared components.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/archive/contact-edit.browser.e2e.ts`
- `apps/web/src/features/crm/route-adapter.test.tsx`
- `apps/web/src/features/crm/views/record-detail.test.tsx`

## Prior art

_not recorded_
