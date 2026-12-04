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
source: backfilled
---

# fix(crm): keep unavailable email creation disabled

[#9154](https://github.com/macro-inc/macro/pull/9154), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Disabling company email sync removes the mobile email action and exposes the unrelated app-wide company creation action.

## Fix

- Keep New email in the floating action slot and disable it when company email sync is off.
- Preserve the existing email composer when sync is enabled and restore the default action when leaving the view.
- Document the disabled action in the CRM guidance.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
