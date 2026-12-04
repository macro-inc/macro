---
pr: 8315
title: "fix(crm): align CSV file picker with app conventions"
date: 2026-10-19
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/views/import-companies.test.tsx"
  - "apps/web/src/features/crm/views/import-companies.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): align CSV file picker with app conventions

[#8315](https://github.com/macro-inc/macro/pull/8315), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

The companies import dialog showed a browser-default file input that did not match the app's controls, with inconsistent spacing.

## Fix

- Replace the native picker UI with the shared upload button and show the selected filename, with a **Change file** action.
- Use standard panel header, body, and footer spacing; wrap controls and filenames on narrow screens.
- Allow selecting the same file again after a failed read, with regression coverage.
- Update the CRM guide with picker behavior.

[Desktop and mobile screenshots](https://gab-dev.tail90e751.ts.net/crm-import-picker/), captured with the real dialog and shared UI components using a stub importer and sample data.

| Desktop | Mobile |
| --- | --- |
|  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/views/import-companies.test.tsx`

## Prior art

_not recorded_
