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
source: enriched
---

# fix(crm): go to the split already showing a contact's company

[#11979](https://github.com/macro-inc/macro/pull/11979), merged 2026-11-24.

## Symptom

Clicking a contact's company opened it again in the current split even if another split already showed it. A domain-matched company tooltip also omitted the full name.

## Root cause

The company action used the CRM record open path with `allowDuplicate`, and the locked property tooltip contained only the reason.

## Fix

Add `followLink` to `CrmRoute.open` and use it from the company action so navigation can reveal an existing split. Include the company name in the lock tooltip.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
