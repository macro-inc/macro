---
pr: 11671
title: "fix(crm): label the sidebar's settings entry \"Settings\""
date: 2026-11-20
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/crm-sidebar.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): label the sidebar's settings entry "Settings"

[#11671](https://github.com/macro-inc/macro/pull/11671), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Inside CRM, the sidebar's settings entry and the page it opens both read "CRM settings", repeating the workspace the user is already in. The entry now reads "Settings" and keeps "CRM settings" as its accessible name, as Calendar's sidebar Settings entry does with "Calendar settings", so it stays distinct from the app rail's own Settings button; the page is titled "Settings" with a "Close settings" back arrow, matching the app's Settings page.

| | Desktop | Phone, sidebar | Phone, settings |
| --- | --- | --- | --- |
| Before |  |  |  |
| After |  |  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/views/crm-workspace.test.tsx`

## Prior art

_not recorded_
