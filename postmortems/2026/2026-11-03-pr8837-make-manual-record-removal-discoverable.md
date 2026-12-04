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
source: enriched
---

# fix(crm): make manual record removal discoverable

[#8837](https://github.com/macro-inc/macro/pull/8837), merged 2026-11-03.

## Symptom

Company and person removal was hard to discover because it was buried in the information panel's Sharing controls.

## Root cause

CRM Overview pages offered no direct visibility action even though the reversible hidden mutations already existed.

## Fix

Add `RecordVisibilityAction` to company and person Overview pages. Gate remove and restore on ownership or administration and explain the company contact cascade and email sync effects before confirmation.

## How it was found

_not recorded_

## Prevention

Add removal and restoration coverage in `features/crm/views/record-detail.test.tsx`.

## Prior art

None found.
