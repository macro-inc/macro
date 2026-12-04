---
pr: 9135
title: "fix(crm): fit record navigation into mobile headers"
date: 2026-10-29
area: "crm"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/MobileCreateButton.tsx"
  - "apps/web/src/components/app/mobile/MobilePageCreateButton.tsx"
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/mobile-insets.browser.e2e.ts"
  - "apps/web/src/features/crm/components/record-section.tsx"
  - "apps/web/src/features/crm/components/record-tabs.tsx"
  - "apps/web/src/features/crm/core/record.ts"
  - "apps/web/src/features/crm/record-tasks-adapter.test.tsx"
  - "apps/web/src/features/crm/record-tasks-adapter.tsx"
  - "apps/web/src/features/crm/views/company-contacts-section.test.tsx"
  - "apps/web/src/features/crm/views/company-contacts-section.tsx"
  - "apps/web/src/features/crm/views/company-detail.tsx"
  - "apps/web/src/features/crm/views/company-emails-section.tsx"
  - "apps/web/src/features/crm/views/contact-emails-section.tsx"
  - "apps/web/src/features/crm/views/copy-link-button.tsx"
  - "apps/web/src/features/crm/views/databases.tsx"
  - "apps/web/src/features/crm/views/record-associations.tsx"
  - "apps/web/src/features/crm/views/record-detail.tsx"
  - "apps/web/src/lib/i18n/locales/en/tabs.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): fit record navigation into mobile headers

[#9135](https://github.com/macro-inc/macro/pull/9135), merged 2026-10-29.

## Symptom

Company and contact navigation could overflow narrow touch headers.

## Root cause

The CRM record header placed section tabs side by side in a space too narrow for all labels and actions.

## Fix

Touch record headers use a labeled switcher that opens a drawer. The layouts also give search and create actions space above the dock and keep desktop tabs.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/browser-test/mobile-insets.browser.e2e.ts` covers touch header layout. `.agents/rules/web/design-system.md` adds the drawer option for controls that outgrow a touch header.

## Prior art

None found.
