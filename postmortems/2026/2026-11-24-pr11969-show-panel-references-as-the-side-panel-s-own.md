---
pr: 11969
title: "fix(crm): show panel References as the side panel's own item rows"
date: 2026-11-24
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/archive/archive.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/archive/entity-preview.tsx"
  - "apps/web/src/features/crm/browser-test/archive/preview-adapters.ts"
  - "apps/web/src/features/crm/components/list-state.tsx"
  - "apps/web/src/features/crm/views/record-associations.tsx"
  - "apps/web/src/features/crm/views/record-item-list.test.tsx"
  - "apps/web/src/features/crm/views/record-item-list.tsx"
  - "docs/design/crm-references-scope.md"
severity: user-facing
source: enriched
---

# fix(crm): show panel References as the side panel's own item rows

[#11969](https://github.com/macro-inc/macro/pull/11969), merged 2026-11-24.

## Symptom

References in CRM contact and company panels used full list typography and spacing, including large touch rows.

## Root cause

`RecordReferencesSection` used the unified list renderer's condensed variant, which still inherited list sizing.

## Fix

Add a panel mode to `crm/views/record-item-list.tsx` for compact icon-and-title rows. Use it for References and provide a matching skeleton.

## How it was found

_not recorded_

## Prevention

`crm/views/record-item-list.test.tsx` covers the panel row behavior.

## Prior art

- [#11953](https://github.com/macro-inc/macro/pull/11953): Aligned the surrounding CRM record panel layout with the shared side-panel scale.
