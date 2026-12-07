---
pr: 9614
title: "fix(crm): align restore and record metadata controls"
date: 2026-11-05
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/archive/archive.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/archive/preview-adapters.ts"
  - "apps/web/src/features/crm/components/record-archived-status.tsx"
  - "apps/web/src/features/crm/components/record-visibility-action.tsx"
  - "apps/web/src/features/crm/views/company-header.tsx"
  - "apps/web/src/features/crm/views/contact-header.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): align restore and record metadata controls

[#9614](https://github.com/macro-inc/macro/pull/9614), merged 2026-11-05.

## Symptom

Archived CRM headings mixed a link-like Restore action with controls of different visible sizes.

## Root cause

The archived status and visibility components used different size and variant settings from adjacent metadata.

## Fix

`record-visibility-action.tsx` uses a compact secondary Restore button. CRM record headings align status and metadata to a 24 px face while keeping 44 px touch targets.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/browser-test/archive/archive.browser.e2e.ts` covers the archive controls.

## Prior art

None found.
