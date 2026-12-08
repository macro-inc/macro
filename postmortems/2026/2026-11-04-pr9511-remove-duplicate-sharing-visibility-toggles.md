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
source: enriched
---

# fix(crm): remove duplicate sharing visibility toggles

[#9511](https://github.com/macro-inc/macro/pull/9511), merged 2026-11-04.

## Symptom

CRM record Sharing repeated the Remove and Restore actions already available on the contact or company.

## Root cause

Both the information panel and the record-level controls exposed the same visibility state.

## Fix

The contact information panel drops its Sharing section, and `company-sharing-section.tsx` keeps only permission-gated Sync Emails. Removal and restoration remain available through the record controls.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/views/record-detail.test.tsx` removes assertions for the duplicate controls.

## Prior art

None found.
