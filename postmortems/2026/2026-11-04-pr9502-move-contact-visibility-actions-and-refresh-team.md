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
source: enriched
---

# fix(crm): move contact visibility actions and refresh team lists

[#9502](https://github.com/macro-inc/macro/pull/9502), merged 2026-11-04.

## Symptom

Hidden contacts could remain in a company's Team list. Visibility actions also lived away from other contact record actions.

## Root cause

Company contact lists did not consistently filter hidden rows, and hide or restore did not refresh the company query.

## Fix

Put contact visibility beside Copy contact link in both record headers. Exclude hidden contacts from company Team lists and refresh those lists after either mutation.

## How it was found

_not recorded_

## Prevention

Updated `crm/queries/contact-visibility.test.tsx` and `crm/views/company-contacts-section.test.tsx`.

## Prior art

None found.
