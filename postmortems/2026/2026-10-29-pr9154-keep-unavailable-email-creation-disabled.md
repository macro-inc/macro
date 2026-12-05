---
pr: 9154
title: "fix(crm): keep unavailable email creation disabled"
date: 2026-10-29
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/views/company-emails-section.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): keep unavailable email creation disabled

[#9154](https://github.com/macro-inc/macro/pull/9154), merged 2026-10-29.

## Symptom

Disabling company email sync on mobile could replace New email with the app-wide company creation action.

## Root cause

`company-emails-section.tsx` removed the view's create action when sync was disabled, exposing the default floating action.

## Fix

The company email section keeps New email mounted with a disabled state. Leaving the view restores the default action.

## How it was found

_not recorded_

## Prevention

`docs/agent-guide/crm.md` and the CRM README document keeping the disabled action mounted.

## Prior art

None found.
