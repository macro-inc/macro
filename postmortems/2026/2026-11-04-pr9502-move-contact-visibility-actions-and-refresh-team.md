---
pr: 9502
title: "fix(crm): move contact visibility actions and refresh team lists"
date: 2026-11-04
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/team/entity-preview.tsx"
  - "apps/web/src/features/crm/browser-test/team/fixture.tsx"
  - "apps/web/src/features/crm/browser-test/team/index.html"
  - "apps/web/src/features/crm/browser-test/team/playwright.config.ts"
  - "apps/web/src/features/crm/browser-test/team/preview-adapters.ts"
  - "apps/web/src/features/crm/browser-test/team/team.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/team/vite.config.ts"
  - "apps/web/src/features/crm/browser-test/visibility.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/visibility.tsx"
  - "apps/web/src/features/crm/components/record-visibility-action.tsx"
  - "apps/web/src/features/crm/crm-contact.tsx"
  - "apps/web/src/features/crm/queries/contact-visibility.test.tsx"
  - "apps/web/src/features/crm/queries/contacts.ts"
  - "apps/web/src/features/crm/views/company-contacts-section.test.tsx"
  - "apps/web/src/features/crm/views/company-contacts-section.tsx"
  - "apps/web/src/features/crm/views/contact-detail.tsx"
  - "apps/web/src/features/crm/views/contact-visibility-button.tsx"
  - "apps/web/src/features/crm/views/record-detail.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): move contact visibility actions and refresh team lists

[#9502](https://github.com/macro-inc/macro/pull/9502), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Contact removal and restoration should be available beside the other record actions, and removed contacts should disappear from company Team lists for every role.

## Fix

- Move the existing contact visibility action beside Copy contact link in both record headers, using eye-slash for removal and eye for restoration.
- Preserve permissions, confirmation and navigation; retain an accessible explanation for disabled actions, restore focus on dismissal and wrap narrow confirmation labels.
- Exclude hidden contacts from company Team lists and refresh company queries after hide or restore, including across navigation. Keep authorized direct-detail restoration and contacts without a company.
- Update CRM guidance.

[Desktop and phone screenshots: visible, hidden and confirmation states](https://gab-dev.tail90e751.ts.net/crm-contact-visibility-toolbar/).

The captures render the actual contact toolbar, Discussion and shared composer with synthetic contact/session data and local query/mutation adapters. They demonstrate UI behavior; they do not verify authenticated backend writes.

| Desktop | Phone |
| --- | --- |
|  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/team/entity-preview.tsx`
- `apps/web/src/features/crm/browser-test/team/fixture.tsx`
- `apps/web/src/features/crm/browser-test/team/index.html`
- `apps/web/src/features/crm/browser-test/team/playwright.config.ts`
- `apps/web/src/features/crm/browser-test/team/preview-adapters.ts`
- `apps/web/src/features/crm/browser-test/team/team.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/team/vite.config.ts`
- `apps/web/src/features/crm/browser-test/visibility.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/visibility.tsx`
- `apps/web/src/features/crm/queries/contact-visibility.test.tsx`
- `apps/web/src/features/crm/views/company-contacts-section.test.tsx`

## Prior art

_not recorded_
