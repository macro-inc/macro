---
pr: 12081
title: "fix(crm): put email sharing beside its status and trim the copy"
date: 2026-11-25
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/privacy/selective.browser.e2e.ts"
  - "apps/web/src/features/crm/views/email-privacy.test.tsx"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): put email sharing beside its status and trim the copy

[#12081](https://github.com/macro-inc/macro/pull/12081), merged 2026-11-25.

## Symptom

The CRM email sharing control appeared far below the status it changed, and blacklist sections repeated explanatory text.

## Root cause

_not recorded_

## Fix

`email-privacy.tsx` places Share or Stop beside the mailbox and sharing status in both settings variants. It uses section descriptions and responsive rows to keep the decision and relevant text together.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/views/email-privacy.test.tsx` and `browser-test/privacy/privacy.browser.e2e.ts` and `selective.browser.e2e.ts` cover the sharing controls and layout.

## Prior art

None found.
