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
source: backfilled
---

# fix(crm): fit record navigation into mobile headers

[#9135](https://github.com/macro-inc/macro/pull/9135), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Company and contact navigation overflows narrow touch headers, while record search and creation actions need consistent placement above the mobile dock.

## Fix

- Replace company/contact touch tabs with a labeled header island and a Switch view drawer, preserving section availability and desktop tabs.
- Honor compact split headers and keep phone record breadcrumbs and actions above the section switcher.
- Keep section labels, neutral-ink selection feedback, dismissal, and focus restoration accessible.
- Make copy-link islands square with larger touch icons.
- Give record search more header spacing and full available width, with email and task filters beside it.
- Replace the app-wide floating New action with each record section’s action, retaining its scope and disabled states.
- Leave the main CRM mobile view strip unchanged and update the CRM guidance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/mobile-insets.browser.e2e.ts`
- `apps/web/src/features/crm/record-tasks-adapter.test.tsx`
- `apps/web/src/features/crm/views/company-contacts-section.test.tsx`

## Prior art

_not recorded_
