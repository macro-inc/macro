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
source: enriched
---

# fix(crm): label the sidebar's settings entry "Settings"

[#11671](https://github.com/macro-inc/macro/pull/11671), merged 2026-11-20.

## Symptom

The CRM sidebar entry and page repeated CRM in their visible Settings labels.

## Root cause

The sidebar and page used CRM-specific visible labels despite being inside Customers.

## Fix

Use Settings as the visible entry and page title, with a distinct CRM settings accessible name for the sidebar entry. Update the close label in `crm-workspace.tsx`.

## How it was found

_not recorded_

## Prevention

Update Settings assertions in `features/crm/views/crm-workspace.test.tsx`.

## Prior art

None found.
