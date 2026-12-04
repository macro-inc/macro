---
pr: 9511
title: "fix(crm): remove duplicate sharing visibility toggles"
date: 2026-11-04
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/views/company-detail.tsx"
  - "apps/web/src/features/crm/views/company-sharing-section.tsx"
  - "apps/web/src/features/crm/views/contact-detail.tsx"
  - "apps/web/src/features/crm/views/contact-sharing-section.tsx"
  - "apps/web/src/features/crm/views/record-detail.test.tsx"
  - "apps/web/src/features/crm/views/record-detail.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): remove duplicate sharing visibility toggles

[#9511](https://github.com/macro-inc/macro/pull/9511), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Sharing repeats the existing confirmed Remove/Restore actions for contacts and companies.

## Fix

- Remove the duplicate visibility toggles and the now-empty contact Sharing section.
- Keep company Sync Emails and its pending, hidden-record and permission gates.
- Preserve existing contact toolbar and company Overview removal controls; remove dead handlers and update CRM guidance.

[Desktop and phone component proof](https://gab-dev.tail90e751.ts.net/crm-sharing-controls/). Captures use actual detail layouts, side panels, Discussion and composer with synthetic data and transport. They do not demonstrate authenticated backend persistence. A repeated phone details-sheet dismissal closed then reopened in the fixture; that interaction is not claimed as verified.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/views/record-detail.test.tsx`

## Prior art

_not recorded_
