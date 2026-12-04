---
pr: 8837
title: "fix(crm): make manual record removal discoverable"
date: 2026-11-03
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/visibility.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/visibility.html"
  - "apps/web/src/features/crm/browser-test/visibility.tsx"
  - "apps/web/src/features/crm/components/record-visibility-action.tsx"
  - "apps/web/src/features/crm/queries/companies.ts"
  - "apps/web/src/features/crm/queries/contacts.ts"
  - "apps/web/src/features/crm/views/company-detail.tsx"
  - "apps/web/src/features/crm/views/contact-detail.tsx"
  - "apps/web/src/features/crm/views/record-detail.test.tsx"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/media/crm-removal/company-desktop.png"
  - "docs/agent-guide/media/crm-removal/contact-phone.png"
severity: user-facing
source: backfilled
---

# fix(crm): make manual record removal discoverable

[#8837](https://github.com/macro-inc/macro/pull/8837), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Removing CRM records was buried in the information panel's Sharing controls. Company and person Overview pages now expose **Remove from CRM** and **Restore to CRM**, with admin/owner gating and confirmation that explains the contact cascade and email-sync effects. The existing reversible hide operations are reused, and the CRM guide documents removal and recovery.

| Desktop company confirmation | Phone person confirmation |
| --- | --- |
|  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/visibility.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/visibility.html`
- `apps/web/src/features/crm/browser-test/visibility.tsx`
- `apps/web/src/features/crm/views/record-detail.test.tsx`

## Prior art

_not recorded_
