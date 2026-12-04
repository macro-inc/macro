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
source: backfilled
---

# fix(crm): align restore and record metadata controls

[#9614](https://github.com/macro-inc/macro/pull/9614), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Archived record headings mix a link-like Restore action with differently sized status and metadata controls.

## Fix

Use a standard secondary Restore button and align Archived, company navigation, and metadata to the compact property-control scale: 24px visible faces with 12px text and icons. Interactive controls retain separate 44px touch targets without enlarging their visible surfaces. Preserve archive permissions, confirmation, pending states, and restoration behavior, and update the matching guides.

[Whole-header before/after screenshots](https://gab-dev.tail90e751.ts.net/crm-restore-button-20261104/sizing/) show real components with synthetic data on desktop, 390px and 320px phones, and a touch tablet.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/archive/archive.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/archive/preview-adapters.ts`

## Prior art

_not recorded_
