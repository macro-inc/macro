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
source: backfilled
---

# fix(crm): put email sharing beside its status and trim the copy

[#12081](https://github.com/macro-inc/macro/pull/12081), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

In CRM settings, **Share my emails with CRM** sat alone at the bottom of the email contribution page, below Team blacklist, My blacklist and Excluded threads, far from the **Sharing off** status it changes. Every section also opened with three or four sentences of explanation, and two of them were identical in both blacklists.

## Fix

The page now follows the CRM settings page's own sections (Who can use CRM, Stages): a section explains itself in `SettingsSection`'s `description` under its title, and an action sits in the `SettingsRow` beside the status it changes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/privacy/selective.browser.e2e.ts`
- `apps/web/src/features/crm/views/email-privacy.test.tsx`

## Prior art

_not recorded_
